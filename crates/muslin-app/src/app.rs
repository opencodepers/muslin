//! The Muslin desktop editor: state, 2D pattern canvas, 3D viewport, timeline, and inspector.

use crate::icons::draw_icon;
use crate::run_link::{decode_run_link, encode_run_link, RunLinkRun};
use crate::spectrum::*;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Layout, PointerButton, Pos2,
    Rect, RichText, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
};
use muslin_core::body::ImportedAvatar;
use muslin_core::decimate::{MeshProcessOptions, RemeshMode};
use muslin_core::export::{
    export_diagnostics, export_fbx_with_texture, write_animation_cache, write_fbx_with_options,
    write_obj_frames, write_obj_with_texture, MeshState,
};
use muslin_core::fit::{critique, FitMetrics};
use muslin_core::generate::{
    generate_from_prompt, generate_from_sketch, GenerateOptions, GeneratedDesign,
};
use muslin_core::geom2d::{distance_point_to_segment, point_in_polygon, polygon_centroid};
use muslin_core::gltf::{
    write_glb, write_glb_with_texture, write_gltf, write_gltf_with_texture, GltfOptions,
};
use muslin_core::pipeline::DesignFlowOptions;
use muslin_core::retopo::write_retopo_obj_with_options;
use muslin_core::templates::{add_rectangular_panel, create_pattern};
use muslin_core::texture::{
    write_texture_png, write_textured_retopo_obj, FabricPaint, FabricPattern,
};
use muslin_core::uv::triangle_uvs;
use muslin_core::uv::UvMethod;
use muslin_core::{
    add_buttonhole, add_dart, add_ik_handle, add_internal_line, add_joint, add_pleat, add_point,
    add_seam, add_sewing, add_tack, add_trim, apply_ik_handle, auto_fit_pattern, blend_rig_clips,
    collision_overlay_vec3, create_clip, default_library_dir, delete_clip, delete_clip_key,
    drag_ik_target_step, duplicate_piece, fasten_button, generate_rig, get_block, grade_nest,
    grade_pattern, grade_set, import_motion_file, import_pattern_file, insert_block, list_library,
    load_from_library, measurement_table, mirror_piece, move_dart, move_joint, move_pleat,
    paint_skin_weights, pose_rig_clip, preview_seam_mapping, remove_buttonhole, remove_dart,
    remove_from_library, remove_internal_line, remove_joint, remove_piece, remove_pleat,
    remove_point, remove_seam, remove_sewing, remove_tack, remove_trim, rename_joint, rename_piece,
    reset_skin_weights, resize_dart, resize_pleat, retarget_clip, retarget_motion_to_rig,
    rotate_dart, save_to_library, seam_length_report, second_rig, set_clip_easing, set_clip_key,
    set_joint_parent, set_outline_point, set_piece_layer, set_pleat, set_pleat_fold,
    set_pleat_spacing, set_segment_kind, set_sewing_stage, set_sewing_timing, set_tack, set_trim,
    set_zipper_open, sew_block, sew_seams, simulate_with_frames, sketch_to_draft,
    solve_ik_handle_report, unsew_block, unsew_seams, update_dart, validation_issues,
    write_pattern_file, AutoFitOptions, AutoFitResult, AvatarMeasurements, AvatarSpec, BezierPath,
    BlockKind, BlockSize, BodyMotion, BodyPose, BodySize, Buttonhole, ClipEasing, DesignDraft,
    FabricKind, GradeSize, IkSolveReport, InternalLineKind, LayerSetting, LibraryEntry, MotionClip,
    MotionRetime, ObjOptions, PaintReport, PathSegment, Pattern, PatternImportOptions, PinTarget,
    Pleat, PleatKind, PointField, PoseBlend, PressureMode, RetopoOptions, RigClip, RigClipPose,
    RigData, SeamEase, SeamRef, SegmentGeometry, SegmentKind, SewingRelation, SimConfig,
    SimulationFrame, SimulationResult, SketchOptions, SolverKind, Tack, TackTarget, TemplateKind,
    Trim, TrimAttachment, TrimKind, ValidationIssue, Vec2 as PVec2, Vec3,
    DEFAULT_TOLERANCE_PERCENT, IK_DEFAULT_ITERATIONS, IK_TARGET_X_MAX_M, IK_TARGET_X_MIN_M,
    IK_TARGET_Y_MAX_M, IK_TARGET_Y_MIN_M,
};
use muslin_core::{
    add_notch, effective_allowances, mesh_edges, notch_geometry, offset_piece_outline,
    pick_uv_edge, remove_notch, set_edge_seam_allowance, set_piece_seam_allowance, NotchKind,
    UvEditDocument,
};
use muslin_core::{delete_selection, transform_selection, SelectionItem, SelectionTransform};
use muslin_render::{
    BackgroundStyle, Camera, CameraPreset, ClothFrame, FloorStyle, LightingPreset, RenderSettings,
    RetopoOverlay, ViewportRenderer,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Pan,
    AddPoint,
    RemovePoint,
    Seam,
    InternalLine,
    Dart,
    Grainline,
}

impl Tool {
    fn icon(self) -> &'static str {
        match self {
            Tool::Select => "mouse-pointer-2",
            Tool::Pan => "hand",
            Tool::AddPoint => "plus",
            Tool::RemovePoint => "minus",
            Tool::Seam => "scissors",
            Tool::InternalLine => "pen-line",
            Tool::Dart => "ruler",
            Tool::Grainline => "move",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Tool::Select => "Select and move points",
            Tool::Pan => "Pan view",
            Tool::AddPoint => "Add point on outline",
            Tool::RemovePoint => "Remove point",
            Tool::Seam => "Toggle seam line",
            Tool::InternalLine => "Draw internal guide line",
            Tool::Dart => "Draw dart line",
            Tool::Grainline => "Draw grain line",
        }
    }
    fn hint(self) -> &'static str {
        match self {
            Tool::Select => "Drag a point or piece, or a selection centre/rotation handle (44 px above it). Shift+click adds points, pieces, darts, trims and buttonholes; Delete removes the selection.",
            Tool::Pan => "Drag to pan the pattern. Scroll to zoom.",
            Tool::AddPoint => "Click an outline segment to insert a point.",
            Tool::RemovePoint => "Click a point to remove it from the outline.",
            Tool::Seam => "Click an outline segment to add or remove a seam line.",
            Tool::InternalLine => "Drag to draw an internal guide line.",
            Tool::Dart => "Drag to draw a dart line.",
            Tool::Grainline => "Drag to draw a grain line.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Studio,
    View3d,
    View2d,
    Ai,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FrameSelect {
    Last,
    Mid,
    First,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModalKind {
    Open,
    Save,
    New,
    AddSewing,
    ExportObj,
    AddTack,
    AddPleat,
    Library,
    ImportPattern,
    RunLink,
    ConfirmDiscard,
}

#[derive(Clone, PartialEq, Eq)]
enum PendingAction {
    New(TemplateKind),
    Open(String),
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExportFormat {
    Obj,
    Retopo,
    Fbx,
    FbxBinary,
    Gltf,
    Glb,
    TexturedObj,
    TexturedGltf,
    TexturedGlb,
    ObjFrames,
    AnimationCache,
}

impl ExportFormat {
    const ALL: [ExportFormat; 11] = [
        ExportFormat::Obj,
        ExportFormat::Retopo,
        ExportFormat::Fbx,
        ExportFormat::FbxBinary,
        ExportFormat::Gltf,
        ExportFormat::Glb,
        ExportFormat::TexturedObj,
        ExportFormat::TexturedGltf,
        ExportFormat::TexturedGlb,
        ExportFormat::ObjFrames,
        ExportFormat::AnimationCache,
    ];

    fn label(self) -> &'static str {
        match self {
            ExportFormat::Obj => "OBJ mesh",
            ExportFormat::Retopo => "Retopo quad OBJ",
            ExportFormat::Fbx => "ASCII FBX 7.4 (.fbx)",
            ExportFormat::FbxBinary => "Binary FBX 7.4 with rig, skin and clips (.fbx)",
            ExportFormat::Gltf => "glTF 2.0 (.gltf)",
            ExportFormat::Glb => "Binary glTF (.glb)",
            ExportFormat::TexturedObj => "Textured OBJ + MTL + PNG",
            ExportFormat::TexturedGltf => "Textured glTF 2.0 (embedded PNG)",
            ExportFormat::TexturedGlb => "Textured binary glTF (embedded PNG)",
            ExportFormat::ObjFrames => "OBJ frame sequence (folder)",
            ExportFormat::AnimationCache => "Animation cache (.json)",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            ExportFormat::Obj | ExportFormat::Retopo | ExportFormat::TexturedObj => {
                "Destination .obj path"
            }
            ExportFormat::Fbx | ExportFormat::FbxBinary => "Destination .fbx path",
            ExportFormat::Gltf | ExportFormat::TexturedGltf => "Destination .gltf path",
            ExportFormat::Glb | ExportFormat::TexturedGlb => "Destination .glb path",
            ExportFormat::ObjFrames => "Destination folder for frame OBJ files",
            ExportFormat::AnimationCache => "Destination animation cache .json path",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            ExportFormat::Obj | ExportFormat::Retopo | ExportFormat::TexturedObj => "obj",
            ExportFormat::Fbx | ExportFormat::FbxBinary => "fbx",
            ExportFormat::Gltf | ExportFormat::TexturedGltf => "gltf",
            ExportFormat::Glb | ExportFormat::TexturedGlb => "glb",
            ExportFormat::ObjFrames => "frames",
            ExportFormat::AnimationCache => "animation.json",
        }
    }

    /// Formats that write a processed cloth mesh (and take the mesh-density controls).
    fn is_cloth_mesh(self) -> bool {
        matches!(
            self,
            ExportFormat::Obj
                | ExportFormat::Fbx
                | ExportFormat::FbxBinary
                | ExportFormat::Gltf
                | ExportFormat::Glb
                | ExportFormat::TexturedObj
                | ExportFormat::TexturedGltf
                | ExportFormat::TexturedGlb
        )
    }

    /// True for formats that bake a fabric-paint texture.
    fn is_textured(self) -> bool {
        matches!(
            self,
            ExportFormat::TexturedObj | ExportFormat::TexturedGltf | ExportFormat::TexturedGlb
        )
    }
}

impl std::str::FromStr for ExportFormat {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "obj" => Ok(ExportFormat::Obj),
            "retopo" | "obj-retopo" => Ok(ExportFormat::Retopo),
            "fbx" => Ok(ExportFormat::Fbx),
            "fbx-binary" | "fbx_binary" | "binary-fbx" => Ok(ExportFormat::FbxBinary),
            "gltf" => Ok(ExportFormat::Gltf),
            "glb" => Ok(ExportFormat::Glb),
            "textured-obj" | "obj-textured" => Ok(ExportFormat::TexturedObj),
            "textured-gltf" | "gltf-textured" => Ok(ExportFormat::TexturedGltf),
            "textured-glb" | "glb-textured" => Ok(ExportFormat::TexturedGlb),
            "obj-frames" | "frames" => Ok(ExportFormat::ObjFrames),
            "animation-cache" | "cache" => Ok(ExportFormat::AnimationCache),
            other => Err(format!(
                "unknown export format '{other}' (expected obj, retopo, fbx, fbx-binary, gltf, glb, textured-obj, textured-gltf, textured-glb, obj-frames, animation-cache)"
            )),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragKind {
    TackA,
    TackTarget,
    TackLineStart,
    TackLineEnd,
    PleatStart,
    PleatEnd,
    DartApex,
    DartLegA,
    DartLegB,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct DragHandle {
    kind: DragKind,
    index: usize,
    line: usize,
}

/// A live drag of the 2D multi-selection: move by the pointer offset or rotate around the
/// selection bounding-box centre. `before` is the pattern at pointer-down; each drag frame
/// re-applies one `transform_selection` edit to it, and release stores one undo step.
#[derive(Clone)]
struct SelDrag {
    kind: SelDragKind,
    pivot: PVec2,
    start_world: PVec2,
    start_angle: f64,
    translation: PVec2,
    rotation_deg: f64,
    before: Pattern,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SelDragKind {
    Move,
    Rotate,
}

/// A live drag of the 3D cloth handles: the ring moves the selected piece in the pattern by a
/// translation solved from the screen drag through the 3D camera projection; the knob above it
/// rotates the piece about its own pattern mean (outline bounding-box centre, the same pivot as
/// the 2D rotation knob) by the change of the pointer's pattern-space angle around the ring.
struct Drag3d {
    kind: Drag3dKind,
    piece: String,
    /// The single selected item dragged by an item handle (point, trim or buttonhole).
    item: Option<SelectionItem>,
    start_screen: Pos2,
    ring_screen: Pos2,
    /// Columns: screen pixels per metre of world X and world Z at the handle anchor.
    basis: [[f64; 2]; 2],
    before: Pattern,
    pivot: PVec2,
    start_angle: f64,
    translation_mm: PVec2,
    rotation_deg: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drag3dKind {
    Move,
    Rotate,
    Item,
}

/// Screen distance in pixels from the 3D move ring up to its rotation knob (same as the web build).
pub const DRAG3D_ROT_OFFSET_PX: f32 = 30.0;
/// Hit radius in pixels of a 3D drag handle on a selected point, trim or buttonhole.
pub const DRAG3D_ITEM_RADIUS_PX: f32 = 16.0;
/// Hit radius in pixels of an IK handle target ring in the desktop 3D view.
pub const IK_TARGET_HANDLE_RADIUS_PX: f32 = 16.0;

/// One live drag of an IK handle target in the 3D view. The pointer delta maps through
/// `muslin_core::drag_ik_target` with the same 0.001 m/px, clamp and 4-decimal rounding as the
/// browser IK pad, so the same pointer delta gives the same target and solve on both clients.
#[derive(Clone)]
struct IkDrag {
    handle_id: String,
    start_screen: Pos2,
    start_target: [f64; 3],
}

/// Screen radius in pixels for picking the nearest cloth vertex under the skin paint brush
/// (same 60 px radius as the browser rig editor).
pub const PAINT_PICK_RADIUS_PX: f32 = 60.0;
/// Minimum pointer travel in pixels between two brush dabs of one paint stroke (same as the web).
pub const PAINT_STROKE_STEP_PX: f32 = 8.0;

/// UI label for a clip easing value (same wording as the browser clip editor).
fn easing_label(easing: ClipEasing) -> &'static str {
    match easing {
        ClipEasing::Linear => "Linear",
        ClipEasing::Step => "Step",
        ClipEasing::EaseIn => "Ease in",
        ClipEasing::EaseOut => "Ease out",
        ClipEasing::EaseInOut => "Ease in-out",
    }
}

/// UI label for a skin paint falloff name.
fn falloff_label(name: &str) -> &'static str {
    match name {
        "linear" => "Linear",
        "constant" => "Constant",
        _ => "Smooth",
    }
}

/// Status line for one skin weight paint, reset or undo, from the core `PaintReport`.
fn format_paint_report(report: &PaintReport) -> String {
    if report.falloff == "reset" {
        format!(
            "Reset to generated weights: {} vertex(es) changed, max delta {:.4}, weight sum {:.4}..{:.4}.",
            report.affected_vertices,
            report.max_weight_delta,
            report.weight_sum_min,
            report.weight_sum_max
        )
    } else {
        format!(
            "Painted joint '{}' on {} vertex(es) ({} falloff, radius {:.3} m, strength {:.2}): max weight delta {:.4}, mean {:.4}, weight sum {:.4}..{:.4}.",
            report.joint_name,
            report.affected_vertices,
            report.falloff,
            report.radius_m,
            report.strength,
            report.max_weight_delta,
            report.mean_weight_delta,
            report.weight_sum_min,
            report.weight_sum_max
        )
    }
}

/// Clip name used by the desktop clip authoring controls: the picked clip, else the preview
/// clip, else the first clip, else a new `authored` clip the core creates on the first key.
fn clip_for_authoring(rig: &RigData, form: &RigForm) -> String {
    if rig.clips.iter().any(|clip| clip.name == form.clip_name) {
        return form.clip_name.clone();
    }
    if rig.clips.iter().any(|clip| clip.name == form.preview_clip) {
        return form.preview_clip.clone();
    }
    rig.clips
        .first()
        .map(|clip| clip.name.clone())
        .unwrap_or_else(|| "authored".to_owned())
}

/// Screen distance in pixels from the selection centre to the rotation knob (same as the web build).
pub const SELECTION_KNOB_OFFSET_PX: f32 = 44.0;
const SELECTION_ITEM_RADIUS_PX: f32 = 14.0;
const SELECTION_CENTRE_RADIUS_PX: f32 = 12.0;
const SELECTION_KNOB_RADIUS_PX: f32 = 14.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SimStatus {
    Idle,
    Running,
    Done,
    Error,
}

enum SimMessage {
    Frame {
        generation: u64,
        frame: SimulationFrame,
    },
    Done {
        generation: u64,
        result: Box<SimulationResult>,
    },
    FitDone {
        generation: u64,
        outcome: Box<AutoFitResult>,
    },
    Error {
        generation: u64,
        message: String,
    },
}

#[derive(Clone)]
struct VertexSel {
    piece: usize,
    segment: Option<String>,
    field: PointField,
}

struct VertexHit {
    piece: usize,
    segment: Option<String>,
    field: PointField,
}

struct SegmentHit {
    piece: usize,
    segment: String,
    t: f64,
}

struct View2D {
    center: PVec2,
    zoom: f32,
    initialized: bool,
}

impl Default for View2D {
    fn default() -> Self {
        Self {
            center: PVec2::zero(),
            zoom: 0.4,
            initialized: false,
        }
    }
}

#[derive(Clone, Default)]
struct SewingForm {
    piece_a: String,
    seam_a: String,
    piece_b: String,
    seam_b: String,
    reverse_b: bool,
    stage: String,
    start_step: String,
    release_step: String,
    ease: Option<SeamEase>,
}

/// Physics and avatar controls edited in the inspector and by headless screenshot flags.
#[derive(Clone)]
pub struct AppSimSettings {
    /// Fabric preset.
    pub fabric: FabricKind,
    /// Constant wind speed in metres per second.
    pub wind_speed_m_s: f64,
    /// Peak gust speed in metres per second.
    pub wind_gust_m_s: f64,
    /// Wind azimuth in degrees: 0 blows toward +Z, 90 toward +X.
    pub wind_direction_deg: f32,
    /// Pressure in pascals along cloth normals.
    pub pressure_pa: f64,
    /// When true, pressure applies only to the selected piece.
    pub pressure_selected_only: bool,
    /// Explicit pressure piece ids (used by headless flags; empty means all pieces).
    pub pressure_piece_ids: Vec<String>,
    /// Avatar body size preset.
    pub body_size: BodySize,
    /// Avatar pose preset.
    pub body_pose: BodyPose,
    /// Spatial-hash self-collision toggle.
    pub self_collision: bool,
    /// Extra separation per layer difference in millimetres.
    pub layer_gap_mm: f64,
    /// Optional custom avatar measurements overriding the body size preset.
    pub avatar_measurements: Option<AvatarMeasurements>,
    /// Optional pose blend overriding the body pose preset.
    pub pose_blend: Option<PoseBlend>,
    /// Imported triangle-mesh avatar (OBJ or glTF/GLB) used for cloth collision and drawing.
    pub imported_avatar: Option<ImportedAvatar>,
    /// Per-piece fabric overrides keyed by piece id.
    pub piece_fabrics: BTreeMap<String, FabricKind>,
    /// Pressure integration mode.
    pub pressure_mode: PressureMode,
    /// Constraint solver variant.
    pub solver: SolverKind,
    /// Generate skeleton, skin weights, and baked walk/turn clips for the result.
    pub rig_animation: bool,
    /// Per-layer fabric and pressure settings.
    pub layer_settings: Vec<LayerSetting>,
    /// Built-in procedural body motion cycle.
    pub body_motion: BodyMotion,
    /// Number of full body motion cycles over the run.
    pub body_motion_cycles: u32,
    /// Optional run-link step count override.
    pub steps: Option<u32>,
    /// Optional run-link spacing override in millimetres.
    pub spacing_mm: Option<f64>,
    /// Optional run-link substeps override.
    pub substeps: Option<u32>,
    /// Optional run-link iteration override.
    pub iterations: Option<u32>,
    /// Optional run-link avatar on/off override.
    pub force_avatar: Option<bool>,
}

impl Default for AppSimSettings {
    fn default() -> Self {
        Self {
            fabric: FabricKind::CottonPoplin,
            wind_speed_m_s: 0.0,
            wind_gust_m_s: 0.0,
            wind_direction_deg: 0.0,
            pressure_pa: 0.0,
            pressure_selected_only: false,
            pressure_piece_ids: Vec::new(),
            body_size: BodySize::Medium,
            body_pose: BodyPose::APose,
            self_collision: true,
            layer_gap_mm: 2.0,
            avatar_measurements: None,
            pose_blend: None,
            imported_avatar: None,
            piece_fabrics: BTreeMap::new(),
            pressure_mode: PressureMode::Direct,
            solver: SolverKind::Pbd,
            rig_animation: false,
            layer_settings: Vec::new(),
            body_motion: BodyMotion::None,
            body_motion_cycles: 1,
            steps: None,
            spacing_mm: None,
            substeps: None,
            iterations: None,
            force_avatar: None,
        }
    }
}

/// Optional physics overrides for the headless screenshot path.
#[derive(Clone, Default)]
pub struct HeadlessSettings {
    /// Override fabric preset.
    pub fabric: Option<FabricKind>,
    /// Override wind speed.
    pub wind_speed: Option<f64>,
    /// Override wind gust speed.
    pub wind_gust: Option<f64>,
    /// Override wind azimuth in degrees.
    pub wind_direction_deg: Option<f32>,
    /// Override pressure in pascals.
    pub pressure_pa: Option<f64>,
    /// Override pressure piece ids.
    pub pressure_pieces: Option<Vec<String>>,
    /// Override avatar body size.
    pub body_size: Option<BodySize>,
    /// Override avatar pose.
    pub body_pose: Option<BodyPose>,
    /// Override self-collision toggle.
    pub self_collision: Option<bool>,
    /// Override layer gap in millimetres.
    pub layer_gap_mm: Option<f64>,
    /// Override the number of headless simulation steps (default 30).
    pub steps: Option<usize>,
    /// Generate a design draft from this prompt before the screenshot (no simulation).
    pub design_prompt: Option<String>,
    /// Trace this SVG/PNG sketch into a design draft before the screenshot (no simulation).
    pub design_sketch: Option<String>,
    /// Override custom avatar measurements.
    pub avatar_measurements: Option<AvatarMeasurements>,
    /// Override pose blend.
    pub pose_blend: Option<PoseBlend>,
    /// Override avatar mannequin/imported-body visibility.
    pub show_avatar: Option<bool>,
    /// Imported triangle-mesh avatar loaded from an OBJ or glTF/GLB file.
    pub imported_avatar: Option<ImportedAvatar>,
    /// Per-piece fabric overrides for headless runs.
    pub piece_fabrics: BTreeMap<String, FabricKind>,
    /// Override pressure integration mode.
    pub pressure_mode: Option<PressureMode>,
    /// Override solver variant.
    pub solver: Option<SolverKind>,
    /// Export format written after a headless run (obj, retopo, gltf, glb, obj-frames, animation-cache).
    pub export_format: Option<String>,
    /// Output path for the headless export.
    pub export_path: Option<PathBuf>,
    /// UI state to show in a screenshot (sewing, measurements, export-dialog, tack-drag, pleat-drag).
    pub ui_demo: Option<String>,
    /// Camera framing preset applied before the screenshot.
    pub camera_preset: Option<CameraPreset>,
    /// Orthographic projection override.
    pub orthographic: Option<bool>,
    /// Fit the camera to the garment bounds before rendering.
    pub fit_to_garment: Option<bool>,
    /// Studio lighting preset.
    pub lighting: Option<LightingPreset>,
    /// Background style.
    pub background: Option<BackgroundStyle>,
    /// Floor style.
    pub floor_style: Option<FloorStyle>,
    /// Overlay names to enable (selection, seams, pins, tacks, collision, wireframe, measurements).
    pub overlays: Option<Vec<String>>,
    /// Selected piece index for overlays.
    pub selected_piece: Option<usize>,
    /// Turntable frame count for headless runs.
    pub turntable_frames: Option<u32>,
    /// Turntable output directory.
    pub turntable_dir: Option<PathBuf>,
    /// Turntable file prefix.
    pub turntable_prefix: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TackTargetKind {
    Point,
    Line,
    EdgeSegment,
    EdgeSeam,
}

impl TackTargetKind {
    fn label(self) -> &'static str {
        match self {
            TackTargetKind::Point => "Point on target piece",
            TackTargetKind::Line => "Line between two points",
            TackTargetKind::EdgeSegment => "Whole outline edge (segment)",
            TackTargetKind::EdgeSeam => "Whole seam line",
        }
    }
}

#[derive(Clone)]
struct TackForm {
    /// Set when the modal edits an existing tack instead of adding a new one.
    editing: Option<String>,
    id: String,
    piece: String,
    ax: String,
    ay: String,
    target_piece: String,
    kind: TackTargetKind,
    tx: String,
    ty: String,
    lx1: String,
    ly1: String,
    lx2: String,
    ly2: String,
    edge_segment: String,
    edge_seam: String,
}

#[derive(Clone)]
struct PleatForm {
    id: String,
    piece: String,
    sx: String,
    sy: String,
    ex: String,
    ey: String,
    width: String,
    depth: String,
    spacing: String,
    kind: PleatKind,
    count: u32,
    fold_direction: i32,
}

type EdgeChoices = (Vec<(String, String)>, Vec<(String, String)>);

type InternalLineRow = (String, String, Option<(f64, f64)>);

#[derive(Clone)]
struct TrimForm {
    kind: TrimKind,
    piece: String,
    line_edge: bool,
    edge: String,
    name: String,
    spacing: f64,
    size: f64,
    offset: f64,
    start: f64,
    material: FabricKind,
    hole_x: f64,
    hole_y: f64,
    hole_angle: f64,
    hole_length: f64,
}

#[derive(Clone)]
struct RigForm {
    selected_joint: usize,
    joint_name: String,
    parent: Option<usize>,
    x: f64,
    y: f64,
    z: f64,
    handle_id: String,
    selected_handle: String,
    target_x: f64,
    target_y: f64,
    target_z: f64,
    source_clip: String,
    target_clip: String,
    sync_joint: Option<usize>,
    preview_clip: String,
    preview_time: f64,
    preview_playing: bool,
    preview_speed: f32,
    preview_show_skeleton: bool,
    paint_joint: String,
    paint_radius: f64,
    paint_strength: f64,
    paint_falloff: String,
    paint_mode: bool,
    paint_status: String,
    clip_name: String,
    new_clip_name: String,
    key_joint: usize,
    key_time: f64,
    key_qx: f64,
    key_qy: f64,
    key_qz: f64,
    key_qw: f64,
    key_easing: String,
    delete_key_time: f64,
    easing_time: f64,
    rig_json_path: String,
}

#[derive(Clone, Copy)]
enum RigAction {
    UpdateJoint,
    AddJoint,
    RemoveJoint,
    AddIk,
    SolveIk,
    Retarget,
    ExportGlb,
    ExportRigJson,
    OpenRigJson,
    CreateClip,
    DeleteClip,
    SetKey,
    DeleteKey,
    SetEasing,
    ResetWeights,
    UndoWeights,
}

impl Default for RigForm {
    fn default() -> Self {
        Self {
            selected_joint: 0,
            joint_name: String::new(),
            parent: None,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            handle_id: "ik_limb".to_owned(),
            selected_handle: String::new(),
            target_x: 0.0,
            target_y: 0.0,
            target_z: 0.0,
            source_clip: "walk".to_owned(),
            target_clip: "walk_template".to_owned(),
            sync_joint: None,
            preview_clip: "walk".to_owned(),
            preview_time: 0.0,
            preview_playing: false,
            preview_speed: 1.0,
            preview_show_skeleton: true,
            paint_joint: String::new(),
            paint_radius: 0.12,
            paint_strength: 0.6,
            paint_falloff: "smooth".to_owned(),
            paint_mode: false,
            paint_status: String::new(),
            clip_name: String::new(),
            new_clip_name: "authored".to_owned(),
            key_joint: 0,
            key_time: 0.0,
            key_qx: 0.0,
            key_qy: 0.0,
            key_qz: 0.0,
            key_qw: 1.0,
            key_easing: "linear".to_owned(),
            delete_key_time: 0.0,
            easing_time: 0.0,
            rig_json_path: "examples/rig/v30_fixture.rig.json".to_owned(),
        }
    }
}

pub struct MuslinApp {
    pattern: Pattern,
    pattern_path: Option<PathBuf>,
    history: Vec<Pattern>,
    history_index: usize,
    selected_piece: Option<usize>,
    selected_vertex: Option<VertexSel>,
    selected_sewing: Option<usize>,
    tool: Tool,
    view: View2D,
    camera: Camera,
    show_avatar: bool,
    show_floor: bool,
    lighting: LightingPreset,
    background: BackgroundStyle,
    floor_style: FloorStyle,
    fit_to_garment: bool,
    show_selection: bool,
    show_seams: bool,
    show_pins: bool,
    show_tacks: bool,
    show_collision: bool,
    show_wireframe: bool,
    show_measurements: bool,
    turntable_frames: u32,
    turntable_dir: String,
    settings: AppSimSettings,
    tack_form: TackForm,
    pleat_form: PleatForm,
    trim_form: TrimForm,
    rig_form: RigForm,
    rig_source: Option<RigData>,
    rig_preview_enabled: bool,
    rig_preview_pose: Option<RigClipPose>,
    rig_preview_elapsed_ms: f64,
    /// Live drag of one IK handle target in the 3D view, if a drag is in progress.
    ik_drag: Option<IkDrag>,
    /// Last measured IK solve report (drag frame, Solve IK button or the rig-ik demo).
    ik_report: Option<IkSolveReport>,
    rig_paint_before: Option<RigData>,
    rig_paint_stroke: Option<Pos2>,
    block_kind: BlockKind,
    block_size: BlockSize,
    frames: Vec<SimulationFrame>,
    current_frame: usize,
    result: Option<SimulationResult>,
    sim_status: SimStatus,
    sim_stale: bool,
    sim_error: Option<String>,
    sim_generation: u64,
    sim_rx: Option<Receiver<SimMessage>>,
    sim_cancel: Option<Arc<AtomicBool>>,
    playing: bool,
    play_accum: f32,
    playback_speed: f32,
    loop_playback: bool,
    pattern_import_path: String,
    pattern_import_scale: f64,
    pattern_import_layer: i32,
    pattern_import_sew: bool,
    pattern_import_error: Option<String>,
    pattern_import_note: Option<String>,
    viewport_renderer: Option<Result<ViewportRenderer, String>>,
    viewport_texture: Option<TextureHandle>,
    viewport_texture_size: [u32; 2],
    viewport_error: Option<String>,
    viewport_dirty: bool,
    viewport_adapter: String,
    drag_point: Option<VertexSel>,
    drag_before: Option<Pattern>,
    drag_handle: Option<DragHandle>,
    selection: Vec<SelectionItem>,
    sel_drag: Option<SelDrag>,
    drag3d: Option<Drag3d>,
    line_drag_start: Option<PVec2>,
    line_drag_preview: Option<PVec2>,
    modal: Option<ModalKind>,
    modal_path: String,
    run_link_error: Option<String>,
    share_base: String,
    share_short_url: String,
    share_short_msg: String,
    share_history: Vec<muslin_core::ShareHistoryEntry>,
    share_history_msg: String,
    share_state_loaded: bool,
    export_format: ExportFormat,
    export_mesh_state: MeshState,
    export_retopo_quads: String,
    export_decimate_triangles: String,
    export_remesh_uniform: bool,
    export_target_edge_mm: String,
    export_process_report: Option<String>,
    export_fabric_pattern: FabricPattern,
    band_select: Option<(Pos2, Pos2)>,
    band_additive: bool,
    headless_ui: Option<String>,
    headless_scroll_offset: f32,
    inspector_search: String,
    section_layer_open: bool,
    section_grading_open: bool,
    section_design_open: bool,
    section_pieces_open: bool,
    sewing_form: SewingForm,
    status_message: String,
    mode: ViewMode,
    headless: bool,
    pointer_world: Option<PVec2>,
    canvas_rect: Rect,
    design_prompt: String,
    design_sketch: String,
    design_draft: Option<DesignDraft>,
    design_previous: Option<Pattern>,
    design_error: Option<String>,
    dirty: bool,
    snap_enabled: bool,
    snap_mm: f64,
    validation_issues: Vec<ValidationIssue>,
    validation_issue: Option<ValidationIssue>,
    pending_action: Option<PendingAction>,
    library_entries: Vec<LibraryEntry>,
    library_dir: PathBuf,
    library_name: String,
    library_error: Option<String>,
    fabric_search: String,
    avatar_import_path: String,
    avatar_import_error: Option<String>,
    piece_name_edit: String,
    piece_duplicate_name: String,
    piece_name_for: Option<String>,
    fit_metrics: Option<FitMetrics>,
    theme_mode: ThemeMode,
    grade_base: GradeSize,
    grade_target: GradeSize,
    grade_nest_spacing: f64,
    grade_export_path: String,
    grade_source: Option<Pattern>,
    grade_status: String,
    motion_path: String,
    motion_clip: Option<MotionClip>,
    motion_error: Option<String>,
    motion_clip_name: String,
    motion_speed: f64,
    motion_start_s: f64,
    motion_use_duration: bool,
    motion_duration_s: f64,
    motion_sample_fps: f64,
    motion_selected_rig_clip: String,
    motion_blend_a: String,
    motion_blend_b: String,
    motion_blend_weight: f64,
    motion_blend_name: String,
    motion_time_s: f64,
    motion_status: String,
    ai_prompt: String,
    ai_sketch: String,
    ai_target_edge: f64,
    ai_retopo_mode: muslin_core::RetopoMode,
    ai_retopo_relax: usize,
    ai_uv_edit: Option<UvEditDocument>,
    ai_uv_selected_island: usize,
    ai_island_du: f64,
    ai_island_dv: f64,
    ai_island_rot_deg: f64,
    ai_island_scale: f64,
    mark_segment: String,
    mark_notch_t: f64,
    mark_notch_kind: NotchKind,
    mark_notch_depth: f64,
    mark_notch_label: String,
    mark_piece_allowance_mm: f64,
    mark_edge_allowance_mm: f64,
    ai_uv_method: UvMethod,
    ai_texture_pattern: FabricPattern,
    ai_base_color: [u8; 3],
    ai_accent_color: [u8; 3],
    ai_texture_size: u32,
    ai_fit_iterations: usize,
    ai_generated: Option<GeneratedDesign>,
    ai_step: String,
    ai_running: bool,
    ai_error: Option<String>,
    ai_rx: Option<Receiver<Result<Box<GeneratedDesign>, String>>>,
    ai_texture_handle: Option<TextureHandle>,
    ai_preview_texture: Option<TextureHandle>,
    ai_preview_size: [u32; 2],
    ai_preview_dirty: bool,
    ai_export_dir: String,
    ai_export_status: String,
    ai_steps_override: Option<usize>,
    show_retopo_overlay: bool,
}

impl MuslinApp {
    /// Create the editor with the built-in T-shirt example, or a pattern loaded from `path`.
    pub fn new(initial_path: Option<PathBuf>, auto_start: bool) -> Self {
        let (pattern, pattern_path) = match initial_path {
            Some(path) => match Pattern::load(&path) {
                Ok(pattern) => (pattern, Some(path)),
                Err(_) => (create_pattern(TemplateKind::Tshirt, None), None),
            },
            None => (create_pattern(TemplateKind::Tshirt, None), None),
        };
        let tack_form = TackForm {
            editing: None,
            id: String::new(),
            piece: String::new(),
            ax: String::new(),
            ay: String::new(),
            target_piece: String::new(),
            kind: TackTargetKind::Point,
            tx: String::new(),
            ty: String::new(),
            lx1: String::new(),
            ly1: String::new(),
            lx2: String::new(),
            ly2: String::new(),
            edge_segment: String::new(),
            edge_seam: String::new(),
        };
        let pleat_form = PleatForm {
            id: String::new(),
            piece: String::new(),
            sx: String::new(),
            sy: String::new(),
            ex: String::new(),
            ey: String::new(),
            width: "50".to_owned(),
            depth: "15".to_owned(),
            spacing: "0".to_owned(),
            kind: PleatKind::Knife,
            count: 1,
            fold_direction: 1,
        };
        let initial_trim = Self::default_trim_form(&pattern);
        let mut app = Self {
            history: vec![pattern.clone()],
            history_index: 0,
            pattern,
            pattern_path,
            selected_piece: Some(0),
            selected_vertex: None,
            selected_sewing: None,
            tool: Tool::Select,
            view: View2D::default(),
            camera: Camera::default(),
            show_avatar: true,
            show_floor: true,
            lighting: LightingPreset::StudioSoftbox,
            background: BackgroundStyle::Studio,
            floor_style: FloorStyle::Grid,
            fit_to_garment: false,
            show_selection: true,
            show_seams: true,
            show_pins: true,
            show_tacks: true,
            show_collision: false,
            show_wireframe: false,
            show_measurements: false,
            turntable_frames: 12,
            turntable_dir: "turntable".to_owned(),
            settings: AppSimSettings::default(),
            tack_form,
            pleat_form,
            trim_form: initial_trim,
            rig_form: RigForm::default(),
            rig_source: None,
            rig_preview_enabled: false,
            rig_preview_pose: None,
            rig_preview_elapsed_ms: 0.0,
            ik_drag: None,
            ik_report: None,
            rig_paint_before: None,
            rig_paint_stroke: None,
            block_kind: BlockKind::Bodice,
            block_size: BlockSize::M,
            frames: Vec::new(),
            current_frame: 0,
            result: None,
            sim_status: SimStatus::Idle,
            sim_stale: false,
            sim_error: None,
            sim_generation: 0,
            sim_rx: None,
            sim_cancel: None,
            playing: false,
            play_accum: 0.0,
            playback_speed: 1.0,
            loop_playback: true,
            pattern_import_path: "examples/patterns/muslin_sample_tee.svg".to_owned(),
            pattern_import_scale: 1.0,
            pattern_import_layer: 0,
            pattern_import_sew: true,
            pattern_import_error: None,
            pattern_import_note: None,
            viewport_renderer: None,
            viewport_texture: None,
            viewport_texture_size: [0, 0],
            viewport_error: None,
            viewport_dirty: true,
            viewport_adapter: String::new(),
            drag_point: None,
            drag_before: None,
            drag_handle: None,
            selection: Vec::new(),
            sel_drag: None,
            drag3d: None,
            line_drag_start: None,
            line_drag_preview: None,
            modal: None,
            run_link_error: None,
            modal_path: String::new(),
            share_base: String::new(),
            share_short_url: String::new(),
            share_short_msg: String::new(),
            share_history: Vec::new(),
            share_history_msg: String::new(),
            share_state_loaded: false,
            export_format: ExportFormat::Obj,
            export_mesh_state: MeshState::Draped,
            export_retopo_quads: String::new(),
            export_decimate_triangles: String::new(),
            export_remesh_uniform: false,
            export_target_edge_mm: String::new(),
            export_process_report: None,
            export_fabric_pattern: FabricPattern::Plain,
            band_select: None,
            band_additive: false,
            headless_ui: None,
            headless_scroll_offset: 0.0,
            inspector_search: String::new(),
            section_layer_open: true,
            section_grading_open: true,
            section_design_open: true,
            section_pieces_open: true,
            sewing_form: SewingForm::default(),
            status_message: "T-shirt example ready. Pattern and 3D viewport are live.".to_owned(),
            mode: ViewMode::Studio,
            headless: false,
            pointer_world: None,
            canvas_rect: Rect::NOTHING,
            design_prompt: "pleated midi skirt in denim".to_owned(),
            design_sketch: String::new(),
            design_draft: None,
            design_previous: None,
            design_error: None,
            dirty: false,
            snap_enabled: true,
            snap_mm: 5.0,
            validation_issues: Vec::new(),
            validation_issue: None,
            pending_action: None,
            library_entries: Vec::new(),
            library_dir: default_library_dir(),
            library_name: String::new(),
            library_error: None,
            fabric_search: String::new(),
            avatar_import_path: String::new(),
            avatar_import_error: None,
            piece_name_edit: String::new(),
            piece_duplicate_name: String::new(),
            piece_name_for: None,
            fit_metrics: None,
            theme_mode: crate::spectrum::load_theme_preference(),
            grade_base: GradeSize::M,
            grade_target: GradeSize::M,
            grade_nest_spacing: 40.0,
            grade_export_path: "graded".to_owned(),
            grade_source: None,
            grade_status: String::new(),
            motion_path: "examples/motion/walk.bvh".to_owned(),
            motion_clip: None,
            motion_error: None,
            motion_clip_name: String::new(),
            motion_speed: 1.0,
            motion_start_s: 0.0,
            motion_use_duration: false,
            motion_duration_s: 1.0,
            motion_sample_fps: 30.0,
            motion_selected_rig_clip: String::new(),
            motion_blend_a: "walk".to_owned(),
            motion_blend_b: String::new(),
            motion_blend_weight: 0.5,
            motion_blend_name: "blend".to_owned(),
            motion_time_s: 0.0,
            motion_status: String::new(),
            ai_prompt: "long sleeve a-line knee dress in denim".to_owned(),
            ai_sketch: String::new(),
            ai_target_edge: 30.0,
            ai_retopo_mode: muslin_core::RetopoMode::FieldAligned,
            ai_retopo_relax: 2,
            ai_uv_edit: None,
            ai_uv_selected_island: 0,
            ai_island_du: 0.05,
            ai_island_dv: 0.0,
            ai_island_rot_deg: 15.0,
            ai_island_scale: 0.85,
            mark_segment: String::new(),
            mark_notch_t: 0.5,
            mark_notch_kind: NotchKind::Single,
            mark_notch_depth: 8.0,
            mark_notch_label: String::new(),
            mark_piece_allowance_mm: 10.0,
            mark_edge_allowance_mm: 15.0,
            ai_uv_method: UvMethod::SeamAware,
            ai_texture_pattern: FabricPattern::DenimTwill,
            ai_base_color: [62, 90, 128],
            ai_accent_color: [226, 218, 198],
            ai_texture_size: 512,
            ai_fit_iterations: 0,
            ai_generated: None,
            ai_step: "pattern".to_owned(),
            ai_running: false,
            ai_error: None,
            ai_rx: None,
            ai_texture_handle: None,
            ai_preview_texture: None,
            ai_preview_size: [0, 0],
            ai_preview_dirty: true,
            ai_export_dir: "muslin-generate".to_owned(),
            ai_export_status: String::new(),
            ai_steps_override: None,
            show_retopo_overlay: false,
        };
        if auto_start {
            app.start_simulation();
        }
        app
    }

    pub fn set_camera(&mut self, camera: Camera) {
        self.camera = camera;
        self.viewport_dirty = true;
    }

    /// Set the UI theme preference (System, Light or Dark).
    /// Configure a live window demo state (used by `muslin-editor --ui-demo trim|blocks|rig`).
    pub fn configure_live_demo(&mut self, demo: &str) {
        if !matches!(
            demo,
            "trim"
                | "blocks"
                | "rig"
                | "rig-ik"
                | "rig-ik-drag"
                | "rig-clips"
                | "rig-paint"
                | "pattern"
                | "layer-stack"
                | "motion"
                | "grading"
                | "dart-pleat"
                | "motion-import"
                | "generate"
                | "generate-input"
                | "generate-pattern"
                | "generate-sew"
                | "generate-sim"
                | "generate-retopo"
                | "generate-uv"
                | "generate-uv-edit"
                | "generate-texture"
                | "generate-export"
        ) {
            self.start_simulation();
            return;
        }
        if demo.starts_with("generate") {
            self.mode = ViewMode::Ai;
            self.headless_ui = Some(demo.to_owned());
            self.headless_scroll_offset = 0.0;
            self.ai_step = ai_step_for_demo(demo).to_owned();
            self.ai_target_edge = 30.0;
            self.ai_retopo_mode = muslin_core::RetopoMode::FieldAligned;
            self.ai_texture_size = 512;
            self.ai_texture_pattern = FabricPattern::DenimTwill;
            self.start_ai_generate();
            return;
        }
        self.pattern = match demo {
            "pattern" => {
                let options = PatternImportOptions::default();
                import_pattern_file(
                    Path::new("examples/patterns/muslin_sample_tee.svg"),
                    &options,
                )
                .map(|(pattern, _)| pattern)
                .unwrap_or_else(|_| create_pattern(TemplateKind::Tshirt, None))
            }
            "layer-stack" => create_pattern(TemplateKind::Layered, None),
            "motion" | "motion-import" => create_pattern(TemplateKind::Tshirt, None),
            "grading" => create_pattern(TemplateKind::Panel, None),
            _ => create_pattern(TemplateKind::Ensemble, None),
        };
        self.pattern_path = None;
        self.history = vec![self.pattern.clone()];
        self.history_index = 0;
        self.result = None;
        self.frames.clear();
        self.current_frame = 0;
        self.selected_piece = Some(0);
        self.selected_sewing = None;
        self.selected_vertex = None;
        self.view.initialized = false;
        self.headless_ui = Some(demo.to_owned());
        self.headless_scroll_offset = 0.0;
        self.trim_form = TrimForm {
            kind: TrimKind::Button,
            piece: "shirt_front".to_owned(),
            line_edge: true,
            edge: "button_placket".to_owned(),
            name: "Placket buttons".to_owned(),
            spacing: 70.0,
            size: 17.0,
            offset: 0.0,
            start: 0.0,
            material: FabricKind::Leather,
            hole_x: 0.0,
            hole_y: 190.0,
            hole_angle: 0.0,
            hole_length: 22.0,
        };
        self.block_kind = BlockKind::Bodice;
        self.block_size = BlockSize::M;
        if demo == "blocks" {
            let seam_refs: Vec<(String, String)> = self
                .pattern
                .pieces
                .iter()
                .flat_map(|piece| {
                    piece
                        .seam_lines
                        .iter()
                        .map(move |seam| (piece.id.clone(), seam.id.clone()))
                })
                .collect();
            if seam_refs.len() >= 2 {
                let _ = sew_seams(
                    &mut self.pattern,
                    &seam_refs[0].0,
                    &seam_refs[0].1,
                    &seam_refs[1].0,
                    &seam_refs[1].1,
                    Some("Any seam pair"),
                    false,
                );
            }
            self.history = vec![self.pattern.clone()];
            self.history_index = 0;
        }
        if matches!(
            demo,
            "rig" | "rig-ik" | "rig-ik-drag" | "rig-clips" | "rig-paint"
        ) {
            self.settings.rig_animation = true;
        }
        if demo == "pattern" {
            self.modal = Some(ModalKind::ImportPattern);
            self.pattern_import_path = "examples/patterns/muslin_sample_tee.svg".to_owned();
            self.pattern_import_error = None;
        }
        if demo == "layer-stack" {
            self.sync_layer_settings();
            apply_demo_layer_settings(&mut self.settings);
        }
        if demo == "motion" {
            self.settings.body_motion = BodyMotion::Walk;
            self.settings.body_motion_cycles = 1;
        }
        if demo == "dart-pleat" {
            let has_dart = self.selected_piece.is_some_and(|index| {
                self.pattern
                    .pieces
                    .get(index)
                    .is_some_and(|piece| piece.internal_lines.iter().any(|l| l.dart.is_some()))
            });
            if !has_dart {
                let _ = self.add_default_dart_at_selected();
            }
        }
        if demo == "motion-import" {
            self.settings.rig_animation = true;
            self.motion_path = "examples/motion/walk.bvh".to_owned();
            let _ = self.load_motion_clip_from_path();
        }
        self.start_simulation();
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode) {
        self.theme_mode = mode;
    }

    /// Test hook for the egui_kittest window snapshots: scroll the inspector to a fixed offset
    /// before the first frame and hide the GPU adapter label, so the reference image does not
    /// depend on the adapter of the machine that runs the test.
    #[cfg(test)]
    pub(crate) fn prepare_window_snapshot(&mut self, inspector_scroll: f32) {
        self.headless_scroll_offset = inspector_scroll;
        self.viewport_adapter.clear();
    }

    fn ai_paint(&self) -> FabricPaint {
        FabricPaint {
            pattern: self.ai_texture_pattern,
            base_color: self.ai_base_color,
            accent_color: self.ai_accent_color,
            stripe_width: 0.30,
            stripe_spacing: 0.60,
            size: self.ai_texture_size.clamp(64, 4096),
        }
    }

    fn ai_generate_options(&self) -> Result<GenerateOptions, String> {
        if !self.ai_target_edge.is_finite() || self.ai_target_edge <= 0.0 {
            return Err("Retopo target edge must be a positive number of millimetres.".to_owned());
        }
        let steps = self
            .ai_steps_override
            .unwrap_or(if self.headless { 40 } else { 80 })
            .max(1);
        let sim = SimConfig {
            avatar: true,
            steps,
            spacing_mm: if self.headless { 45.0 } else { 35.0 },
            substeps: if self.headless { 1 } else { 2 },
            iterations: if self.headless { 5 } else { 8 },
            ..SimConfig::default()
        };
        Ok(GenerateOptions {
            flow: DesignFlowOptions {
                max_iterations: if self.headless {
                    0
                } else {
                    self.ai_fit_iterations.min(2)
                },
                sim,
                frame_stride: 0,
            },
            target_edge_mm: Some(self.ai_target_edge),
            uv_method: self.ai_uv_method,
            retopo_mode: self.ai_retopo_mode,
            field_relax_iterations: self.ai_retopo_relax,
            texture: self.ai_paint(),
        })
    }

    fn start_ai_generate(&mut self) {
        if self.ai_running {
            return;
        }
        let options = match self.ai_generate_options() {
            Ok(options) => options,
            Err(err) => {
                self.ai_error = Some(err);
                return;
            }
        };
        let prompt = self.ai_prompt.trim().to_owned();
        let sketch = self.ai_sketch.trim().to_owned();
        if prompt.is_empty() && sketch.is_empty() {
            self.ai_error = Some("Enter a prompt or a sketch path first.".to_owned());
            return;
        }
        self.ai_running = true;
        self.ai_error = None;
        self.ai_export_status.clear();
        self.status_message =
            "AI Studio: generating pattern, sewing, simulation, retopo, UV, and texture offline..."
                .to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = if !sketch.is_empty() {
                generate_from_sketch(
                    Path::new(&sketch),
                    &SketchOptions {
                        target_mm: 560.0,
                        propose_back: true,
                        ..SketchOptions::default()
                    },
                    &options,
                )
            } else {
                generate_from_prompt(&prompt, &options)
            };
            let _ = tx.send(result.map(Box::new).map_err(|err| err.to_string()));
        });
        self.ai_rx = Some(rx);
    }

    fn poll_ai(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.ai_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(generated)) => {
                self.ai_rx = None;
                self.apply_generated(*generated);
                ctx.request_repaint();
            }
            Ok(Err(err)) => {
                self.ai_rx = None;
                self.ai_running = false;
                self.ai_error = Some(err.clone());
                self.status_message = format!("AI Studio generation failed: {err}");
                ctx.request_repaint();
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
            Err(TryRecvError::Disconnected) => {
                self.ai_rx = None;
                self.ai_running = false;
                self.ai_error = Some("AI generation worker stopped unexpectedly.".to_owned());
                ctx.request_repaint();
            }
        }
    }

    fn generate_ai_sync(&mut self) -> Result<(), String> {
        self.ai_error = None;
        self.ai_export_status.clear();
        let options = self.ai_generate_options()?;
        let prompt = self.ai_prompt.trim().to_owned();
        let sketch = self.ai_sketch.trim().to_owned();
        let generated = if !sketch.is_empty() {
            generate_from_sketch(
                Path::new(&sketch),
                &SketchOptions {
                    target_mm: 560.0,
                    propose_back: true,
                    ..SketchOptions::default()
                },
                &options,
            )
        } else if prompt.is_empty() {
            return Err("Enter a prompt or a sketch path first.".to_owned());
        } else {
            generate_from_prompt(&prompt, &options)
        }
        .map_err(|err| err.to_string())?;
        self.apply_generated(generated);
        Ok(())
    }

    fn apply_generated(&mut self, generated: GeneratedDesign) {
        self.ai_generated = Some(generated);
        let Some(data) = self.ai_generated.as_ref() else {
            return;
        };
        let pattern = data.flow.pattern.clone();
        let result = data.flow.result.clone();
        let fabric = data.spec.as_ref().map(|spec| spec.fabric);
        let summary = format!(
            "AI Studio generated '{}' offline: {} quads, {} UV island(s), {} {} px.",
            pattern.name,
            data.retopo.quads.len(),
            data.retopo.uv_layout.island_count,
            data.texture.pattern.label(),
            data.texture.width
        );
        let body_positions_m = result
            .avatar_mesh
            .as_ref()
            .and_then(|mesh| mesh.posed_vertices_at(result.summary.simulated_time_s).ok());
        let frame = SimulationFrame {
            step: result.summary.step_count,
            simulated_time_s: result.summary.simulated_time_s,
            positions_m: result.positions_m.clone(),
            body_positions_m,
        };
        self.pattern = pattern;
        self.pattern_path = None;
        self.design_draft = None;
        self.design_previous = None;
        self.design_prompt = self.ai_prompt.clone();
        self.design_sketch = self.ai_sketch.clone();
        if let Some(fabric) = fabric {
            self.settings.fabric = fabric;
        }
        self.fit_metrics = Some(critique(&self.pattern, &result, &result.config));
        self.result = Some(result);
        self.frames = vec![frame];
        self.current_frame = 0;
        self.sim_status = SimStatus::Done;
        self.sim_stale = false;
        self.sim_error = None;
        self.selected_piece = Some(0);
        self.selected_sewing = None;
        self.selected_vertex = None;
        self.view.initialized = false;
        self.viewport_dirty = true;
        self.ai_preview_dirty = true;
        self.ai_texture_handle = None;
        self.ai_preview_texture = None;
        self.ai_preview_size = [0, 0];
        self.ai_running = false;
        self.ai_error = None;
        self.ai_export_status.clear();
        if !AI_STEP_IDS.contains(&self.ai_step.as_str()) {
            self.ai_step = "pattern".to_owned();
        }
        self.history.push(self.pattern.clone());
        self.history_index = self.history.len() - 1;
        self.ai_init_uv_state();
        self.refresh_validation();
        self.status_message = summary;
    }

    fn ai_init_uv_state(&mut self) {
        self.ai_uv_selected_island = 0;
        let Some(result) = self
            .ai_generated
            .as_ref()
            .map(|data| data.flow.result.clone())
        else {
            self.ai_uv_edit = None;
            return;
        };
        let mut doc = self
            .pattern
            .uv_edit
            .clone()
            .filter(|doc| doc.validate_against(&result).is_ok())
            .unwrap_or_else(|| UvEditDocument::new(self.pattern.name.clone(), &result));
        match doc.apply(&result) {
            Ok((layout, overlap)) => {
                self.ai_uv_edit = Some(doc.clone());
                self.pattern.uv_edit = Some(doc);
                if let Some(data) = self.ai_generated.as_mut() {
                    data.flow.pattern.uv_edit = self.pattern.uv_edit.clone();
                    data.retopo.uv_layout = layout;
                    data.uv_overlap = overlap;
                }
                self.ai_preview_dirty = true;
            }
            Err(err) => {
                self.ai_uv_edit = None;
                self.ai_error = Some(format!("UV edit could not be applied: {err}"));
            }
        }
    }

    fn ai_sync_uv(&mut self) {
        let Some(result) = self
            .ai_generated
            .as_ref()
            .map(|data| data.flow.result.clone())
        else {
            return;
        };
        let Some(doc) = self.ai_uv_edit.as_mut() else {
            return;
        };
        match doc.apply(&result) {
            Ok((layout, overlap)) => {
                let islands = layout.island_count;
                let seams = doc.manual_seams.len();
                if let Some(data) = self.ai_generated.as_mut() {
                    data.retopo.uv_layout = layout;
                    data.uv_overlap = overlap.clone();
                    if let Some(step) = data.steps.iter_mut().find(|step| step.id == "uv") {
                        step.summary = format!(
                            "Unwrapped {islands} island(s) with seam-aware LSCM; {seams} manual seam(s); {} overlapping pair(s).",
                            overlap.overlapping_pairs
                        );
                        for metric in &mut step.metrics {
                            if metric.label == "Islands" {
                                metric.value = islands.to_string();
                            }
                        }
                    }
                }
                self.pattern.uv_edit = Some(doc.clone());
                if let Some(data) = self.ai_generated.as_mut() {
                    data.flow.pattern.uv_edit = self.pattern.uv_edit.clone();
                }
                self.ai_error = None;
                self.dirty = true;
                self.ai_preview_dirty = true;
                self.status_message = if overlap.overlap_free {
                    format!("UV edit: {seams} manual seam(s), {islands} island(s), overlap-free")
                } else {
                    format!(
                        "UV edit: {seams} manual seam(s), {islands} island(s), {} overlapping pair(s)",
                        overlap.overlapping_pairs
                    )
                };
            }
            Err(err) => {
                self.ai_error = Some(format!("UV edit failed: {err}"));
            }
        }
    }

    fn ai_toggle_uv_seam(&mut self, edge: (u32, u32)) {
        let Some(result) = self
            .ai_generated
            .as_ref()
            .map(|data| data.flow.result.clone())
        else {
            return;
        };
        let Some(doc) = self.ai_uv_edit.as_mut() else {
            return;
        };
        let seams = doc.seam_set();
        let key = (edge.0.min(edge.1), edge.0.max(edge.1));
        let outcome = if seams.contains(&key) {
            doc.unmark_seam(&result, edge.0, edge.1).map(|_| false)
        } else {
            doc.mark_seam(&result, edge.0, edge.1)
        };
        match outcome {
            Ok(added) => {
                self.ai_error = None;
                self.ai_sync_uv();
                self.status_message = if added {
                    format!("UV seam marked on edge {}-{}", key.0, key.1)
                } else {
                    format!("UV seam unmarked on edge {}-{}", key.0, key.1)
                };
            }
            Err(err) => self.ai_error = Some(format!("UV seam edit failed: {err}")),
        }
    }

    fn ai_pick_uv_at(&mut self, pos: Pos2, rect: Rect) {
        let square = fit_rect_in(rect.shrink(18.0), 1.0);
        if !square.contains(pos) || square.width() <= 0.0 || square.height() <= 0.0 {
            return;
        }
        let uv = [
            ((pos.x - square.left()) / square.width()) as f64,
            (1.0 - (pos.y - square.top()) / square.height()) as f64,
        ];
        let Some(data) = self.ai_generated.as_ref() else {
            return;
        };
        let edge = pick_uv_edge(
            &data.flow.result,
            &data.retopo.uv_layout,
            uv,
            16.0 / square.width() as f64,
        );
        if let Some(edge) = edge {
            self.ai_toggle_uv_seam(edge);
        } else {
            self.status_message = "No mesh edge near the click in the UV atlas.".to_owned();
        }
    }

    fn ai_pick_seam_3d(&mut self, pos: Pos2, image_rect: Rect) {
        if !image_rect.contains(pos) || image_rect.width() <= 0.0 || image_rect.height() <= 0.0 {
            return;
        }
        let Some(result) = self
            .ai_generated
            .as_ref()
            .map(|data| data.flow.result.clone())
        else {
            return;
        };
        let w = AI_PREVIEW_SIZE[0] as f32;
        let h = AI_PREVIEW_SIZE[1] as f32;
        let projected: Vec<Option<[f32; 2]>> = result
            .positions_m
            .iter()
            .map(|p| {
                muslin_render::project_to_viewport(
                    &self.camera,
                    w,
                    h,
                    [p.x as f32, p.y as f32, p.z as f32],
                )
            })
            .collect();
        let to_local = |pt: [f32; 2]| -> [f32; 2] {
            [
                pt[0] * image_rect.width() / w,
                pt[1] * image_rect.height() / h,
            ]
        };
        let local = [pos.x - image_rect.left(), pos.y - image_rect.top()];
        let mut best: Option<((u32, u32), f32)> = None;
        for (a, b) in mesh_edges(&result) {
            let (Some(pa), Some(pb)) = (
                projected.get(a as usize).copied().flatten(),
                projected.get(b as usize).copied().flatten(),
            ) else {
                continue;
            };
            let pa = to_local(pa);
            let pb = to_local(pb);
            let dx = pb[0] - pa[0];
            let dy = pb[1] - pa[1];
            let len_sq = dx * dx + dy * dy;
            let t = if len_sq <= 1e-6 {
                0.0
            } else {
                (((local[0] - pa[0]) * dx + (local[1] - pa[1]) * dy) / len_sq).clamp(0.0, 1.0)
            };
            let cx = pa[0] + dx * t;
            let cy = pa[1] + dy * t;
            let distance = ((local[0] - cx).powi(2) + (local[1] - cy).powi(2)).sqrt();
            if distance <= 14.0 && best.is_none_or(|(_, d)| distance < d) {
                best = Some(((a, b), distance));
            }
        }
        if let Some((edge, _)) = best {
            self.ai_toggle_uv_seam(edge);
        } else {
            self.status_message = "No mesh edge near the click in the 3D view.".to_owned();
        }
    }

    fn ai_apply_demo_uv_edit(&mut self) {
        let Some(result) = self
            .ai_generated
            .as_ref()
            .map(|data| data.flow.result.clone())
        else {
            return;
        };
        let candidate = demo_uv_cut_path(&result, 0);
        let base_islands = self
            .ai_generated
            .as_ref()
            .map(|data| data.flow.pattern.uv_edit.clone())
            .is_some();
        if candidate.len() >= 2 {
            if let Some(doc) = self.ai_uv_edit.as_mut() {
                for &(a, b) in &candidate {
                    let _ = doc.mark_seam(&result, a, b);
                }
            }
            self.ai_sync_uv();
            let islands = self
                .ai_generated
                .as_ref()
                .map(|data| data.retopo.uv_layout.island_count)
                .unwrap_or(0);
            let base = muslin_core::uv::seam_aware_uv_layout(&result)
                .map(|layout| layout.island_count)
                .unwrap_or(0);
            if islands > base {
                if base_islands {
                    self.dirty = true;
                }
                self.ai_step = "uv".to_owned();
                self.ai_preview_dirty = true;
                return;
            }
            // The path did not split the piece; reset and fall back to a single seam edge.
            if let Some(doc) = self.ai_uv_edit.as_mut() {
                *doc = UvEditDocument::new(self.pattern.name.clone(), &result);
            }
        }
        let mut interior: Vec<(u32, u32)> = Vec::new();
        for (a, b) in mesh_edges(&result) {
            let key = (a.min(b), a.max(b));
            let count = result
                .triangles
                .iter()
                .filter(|tri| {
                    (0..3).any(|k| {
                        let (x, y) = (tri[k], tri[(k + 1) % 3]);
                        (x.min(y), x.max(y)) == key
                    })
                })
                .count();
            if count == 2 {
                interior.push((a, b));
            }
        }
        let seams: Vec<(u32, u32)> = if interior.len() >= 12 {
            vec![
                interior[interior.len() * 2 / 5],
                interior[interior.len() * 3 / 5],
            ]
        } else {
            interior.iter().take(2).copied().collect()
        };
        if let Some(doc) = self.ai_uv_edit.as_mut() {
            for (a, b) in seams {
                let _ = doc.mark_seam(&result, a, b);
            }
        }
        self.ai_sync_uv();
        self.ai_step = "uv".to_owned();
        self.ai_preview_dirty = true;
    }

    fn apply_demo_markings(&mut self) {
        let Some(piece) = self.pattern.pieces.first() else {
            return;
        };
        let piece_id = piece.id.clone();
        let segments: Vec<String> = piece
            .outline
            .segments
            .iter()
            .map(|segment| segment.id.clone())
            .collect();
        let _ = set_piece_seam_allowance(&mut self.pattern, &piece_id, 10.0);
        if segments.len() >= 2 {
            let _ = set_edge_seam_allowance(&mut self.pattern, &piece_id, &segments[0], 16.0);
            let _ = add_notch(
                &mut self.pattern,
                &piece_id,
                &segments[1],
                0.5,
                NotchKind::Single,
                9.0,
                Some("center".to_owned()),
                Some("notch-center".to_owned()),
            );
            if segments.len() >= 3 {
                let _ = add_notch(
                    &mut self.pattern,
                    &piece_id,
                    &segments[2],
                    0.35,
                    NotchKind::Double,
                    10.0,
                    Some("match".to_owned()),
                    None,
                );
            }
        }
        self.mark_segment = segments.first().cloned().unwrap_or_default();
        self.history = vec![self.pattern.clone()];
        self.history_index = 0;
        self.refresh_validation();
    }

    fn ensure_ai_textures(&mut self, ctx: &egui::Context) {
        if self.ai_texture_handle.is_none() {
            if let Some(data) = self.ai_generated.as_ref() {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [data.texture.width as usize, data.texture.height as usize],
                    &data.texture.pixels,
                );
                self.ai_texture_handle =
                    Some(ctx.load_texture("muslin-ai-texture", image, TextureOptions::LINEAR));
            }
        }
        if self.ai_step == "simulate" || self.ai_step == "retopo" || self.show_retopo_overlay {
            self.ensure_ai_preview_texture(ctx);
        }
    }

    fn ensure_ai_preview_texture(&mut self, ctx: &egui::Context) {
        if self.ai_generated.is_none() {
            return;
        }
        if self.headless && self.ai_preview_texture.is_some() {
            return;
        }
        let size = AI_PREVIEW_SIZE;
        if !self.ai_preview_dirty
            && self.ai_preview_texture.is_some()
            && self.ai_preview_size == size
        {
            return;
        }
        if self.viewport_renderer.is_none() {
            match ViewportRenderer::new() {
                Ok(renderer) => {
                    self.viewport_adapter = renderer.adapter_description();
                    self.viewport_renderer = Some(Ok(renderer));
                }
                Err(err) => {
                    self.viewport_renderer = Some(Err(err.clone()));
                    self.ai_error = Some(format!("3D preview unavailable: {err}"));
                    return;
                }
            }
        }
        let renderer = match self.viewport_renderer.as_ref() {
            Some(Ok(renderer)) => renderer,
            Some(Err(err)) => {
                self.ai_error = Some(format!("3D preview unavailable: {err}"));
                return;
            }
            None => return,
        };
        match self.render_ai_preview_rgba(renderer, size) {
            Ok(rgba) => {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [size[0] as usize, size[1] as usize],
                    &rgba,
                );
                match &mut self.ai_preview_texture {
                    Some(handle) => handle.set(image, TextureOptions::LINEAR),
                    None => {
                        self.ai_preview_texture = Some(ctx.load_texture(
                            "muslin-ai-preview",
                            image,
                            TextureOptions::LINEAR,
                        ));
                    }
                }
                self.ai_preview_size = size;
                self.ai_preview_dirty = false;
            }
            Err(err) => {
                self.ai_error = Some(format!("AI preview render failed: {err}"));
            }
        }
    }

    fn render_ai_preview_rgba(
        &self,
        renderer: &ViewportRenderer,
        px: [u32; 2],
    ) -> Result<Vec<u8>, String> {
        let Some(data) = self.ai_generated.as_ref() else {
            return Err("No generated garment to preview.".to_owned());
        };
        let result = &data.flow.result;
        let body_positions = result
            .avatar_mesh
            .as_ref()
            .and_then(|mesh| mesh.posed_vertices_at(result.summary.simulated_time_s).ok());
        let retopo_active = self.ai_step == "retopo" || self.show_retopo_overlay;
        let frame = ClothFrame {
            positions: &result.positions_m,
            body_positions: body_positions.as_deref(),
            triangles: &result.triangles,
            pieces: &result.pieces,
            pattern_positions_mm: if result.pattern_positions_mm.len() == result.positions_m.len() {
                Some(&result.pattern_positions_mm)
            } else {
                None
            },
            seam_lines: &result.seam_lines,
            pinned_particles: &result.pinned_particles,
            tacks: &result.tacks,
            trims: &result.trims,
            buttonholes: &result.buttonholes,
            retopo: if retopo_active {
                Some(RetopoOverlay {
                    positions_m: &data.retopo.positions_m,
                    quads: &data.retopo.quads,
                })
            } else {
                None
            },
        };
        let mut settings = RenderSettings {
            width: px[0],
            height: px[1],
            camera: Camera {
                yaw_deg: 22.0,
                pitch_deg: 6.0,
                fov_deg: 30.0,
                ..Camera::default()
            },
            show_avatar: true,
            show_floor: true,
            lighting: LightingPreset::StudioSoftbox,
            background: BackgroundStyle::Studio,
            floor_style: FloorStyle::Grid,
            fit_to_garment: true,
            show_selection: false,
            show_seams: false,
            show_pins: false,
            show_tacks: false,
            show_collision: false,
            show_wireframe: false,
            show_measurements: false,
            ground_y_m: result.config.ground_y_m as f32,
            ..RenderSettings::default()
        };
        settings.body_size = result.config.body_size;
        settings.body_pose = result.config.body_pose;
        settings.avatar_measurements = result.config.avatar_measurements;
        settings.pose_blend = result.config.pose_blend;
        settings.fabric = Some(result.config.fabric);
        renderer.render_rgba(Some(&frame), &settings)
    }

    /// Render the large AI Studio 3D preview into an egui texture (headless screenshot path).
    pub fn prerender_ai_preview(&mut self, ctx: &egui::Context) -> Result<(), String> {
        if self.ai_generated.is_none() {
            return Ok(());
        }
        let renderer = match &self.viewport_renderer {
            Some(Ok(renderer)) => renderer,
            _ => {
                let created = ViewportRenderer::new()
                    .map_err(|err| format!("creating wgpu renderer: {err}"))?;
                self.viewport_adapter = created.adapter_description();
                self.viewport_renderer = Some(Ok(created));
                match self.viewport_renderer.as_ref() {
                    Some(Ok(renderer)) => renderer,
                    _ => return Err("wgpu renderer missing".to_owned()),
                }
            }
        };
        let size = AI_PREVIEW_SIZE;
        let rgba = self.render_ai_preview_rgba(renderer, size)?;
        let image =
            egui::ColorImage::from_rgba_unmultiplied([size[0] as usize, size[1] as usize], &rgba);
        self.ai_preview_texture =
            Some(ctx.load_texture("muslin-ai-preview", image, TextureOptions::LINEAR));
        self.ai_preview_size = size;
        self.ai_preview_dirty = false;
        Ok(())
    }

    fn export_ai_outputs(&mut self) -> Result<String, String> {
        let dir = self.ai_export_dir.trim().to_owned();
        let dir = if dir.is_empty() {
            "muslin-generate".to_owned()
        } else {
            dir
        };
        let paint = self.ai_paint();
        let uv_method = self.ai_uv_method;
        let outcome = match self.ai_generated.as_ref() {
            Some(data) => export_generated_files(data, Path::new(&dir), &paint, uv_method),
            None => Err("Generate a garment before exporting.".to_owned()),
        };
        match outcome {
            Ok(message) => {
                self.ai_export_status = message.clone();
                self.status_message = message.clone();
                Ok(message)
            }
            Err(err) => {
                self.ai_export_status = format!("Export failed: {err}");
                self.ai_error = Some(err.clone());
                Err(err)
            }
        }
    }

    fn draw_ai_inspector(&mut self, ui: &mut Ui) {
        let mut start_generate = false;
        let mut export_clicked = false;
        let mut action_step: Option<String> = None;
        section_label(ui, "AI Studio");
        ui.label(
            RichText::new("Offline and deterministic: a prompt or a clean front/back line sketch becomes a sewn, simulated, retopologised, UV-unwrapped, textured garment. No cloud, API key, or model download.")
                .size(TEXT_MICRO)
                .color(muted()),
        );
        ui.add_space(6.0);
        ui.label(RichText::new("Prompt").size(TEXT_CAPTION).color(muted()));
        ui.add(
            egui::TextEdit::singleline(&mut self.ai_prompt)
                .hint_text("long sleeve dress in denim")
                .desired_width(inspector_width() - 68.0),
        );
        ui.label(
            RichText::new("Sketch path (.svg / .png), optional")
                .size(TEXT_CAPTION)
                .color(muted()),
        );
        ui.add(
            egui::TextEdit::singleline(&mut self.ai_sketch)
                .hint_text("examples/sketch-dress.svg")
                .desired_width(inspector_width() - 68.0),
        );
        ui.add_space(6.0);
        egui::Grid::new("ai-studio-controls")
            .num_columns(2)
            .spacing([8.0, 5.0])
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Retopo edge")
                        .size(TEXT_CAPTION)
                        .color(muted()),
                );
                ui.add(
                    egui::DragValue::new(&mut self.ai_target_edge)
                        .speed(1.0)
                        .range(10.0..=80.0)
                        .suffix(" mm"),
                );
                ui.end_row();
                ui.label(
                    RichText::new("Retopo mode")
                        .size(TEXT_CAPTION)
                        .color(muted()),
                );
                egui::ComboBox::from_id_salt("ai-retopo-mode")
                    .selected_text(match self.ai_retopo_mode {
                        muslin_core::RetopoMode::TargetEdge => "Target edge",
                        muslin_core::RetopoMode::FieldAligned => "Field-aligned loops",
                    })
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.ai_retopo_mode,
                            muslin_core::RetopoMode::TargetEdge,
                            "Target edge",
                        );
                        ui.selectable_value(
                            &mut self.ai_retopo_mode,
                            muslin_core::RetopoMode::FieldAligned,
                            "Field-aligned loops",
                        );
                    });
                ui.end_row();
                if self.ai_retopo_mode == muslin_core::RetopoMode::FieldAligned {
                    ui.label(
                        RichText::new("Field relax")
                            .size(TEXT_CAPTION)
                            .color(muted()),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.ai_retopo_relax)
                            .speed(1.0)
                            .range(0..=6)
                            .suffix(" passes"),
                    );
                    ui.end_row();
                }
                ui.label(
                    RichText::new("Fit retries")
                        .size(TEXT_CAPTION)
                        .color(muted()),
                );
                ui.add(
                    egui::DragValue::new(&mut self.ai_fit_iterations)
                        .speed(1.0)
                        .range(0..=2),
                );
                ui.end_row();
                ui.label(RichText::new("UV method").size(TEXT_CAPTION).color(muted()));
                egui::ComboBox::from_id_salt("ai-uv-method")
                    .selected_text(match self.ai_uv_method {
                        UvMethod::SeamAware => "Seam-aware LSCM",
                        UvMethod::Shelf => "Shelf",
                    })
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.ai_uv_method,
                            UvMethod::SeamAware,
                            "Seam-aware LSCM",
                        );
                        ui.selectable_value(&mut self.ai_uv_method, UvMethod::Shelf, "Shelf");
                    });
                ui.end_row();
                ui.label(RichText::new("Texture").size(TEXT_CAPTION).color(muted()));
                egui::ComboBox::from_id_salt("ai-texture-pattern")
                    .selected_text(self.ai_texture_pattern.label())
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for pattern in [
                            FabricPattern::Plain,
                            FabricPattern::Stripes,
                            FabricPattern::Checks,
                            FabricPattern::DenimTwill,
                        ] {
                            ui.selectable_value(
                                &mut self.ai_texture_pattern,
                                pattern,
                                pattern.label(),
                            );
                        }
                    });
                ui.end_row();
                ui.label(
                    RichText::new("Texture size")
                        .size(TEXT_CAPTION)
                        .color(muted()),
                );
                egui::ComboBox::from_id_salt("ai-texture-size")
                    .selected_text(format!("{} px", self.ai_texture_size))
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for size in [256u32, 512, 1024] {
                            ui.selectable_value(
                                &mut self.ai_texture_size,
                                size,
                                format!("{size} px"),
                            );
                        }
                    });
                ui.end_row();
                ui.label(
                    RichText::new("Base / accent")
                        .size(TEXT_CAPTION)
                        .color(muted()),
                );
                ui.horizontal(|ui| {
                    ui.color_edit_button_srgb(&mut self.ai_base_color);
                    ui.color_edit_button_srgb(&mut self.ai_accent_color);
                    ui.label(
                        RichText::new(format!(
                            "#{:02x}{:02x}{:02x}",
                            self.ai_base_color[0], self.ai_base_color[1], self.ai_base_color[2]
                        ))
                        .size(TEXT_MICRO)
                        .color(faint()),
                    );
                });
                ui.end_row();
            });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if action_button(
                ui,
                if self.ai_running {
                    "rotate-3d"
                } else {
                    "sparkles"
                },
                if self.ai_running {
                    "Generating"
                } else {
                    "Generate garment"
                },
                true,
                !self.ai_running,
            )
            .clicked()
            {
                start_generate = true;
            }
            if self.ai_running {
                pill(ui, "RUNNING", warning());
            } else if self.ai_generated.is_some() {
                pill(ui, "OFFLINE", success());
            }
        });
        if let Some(err) = &self.ai_error {
            ui.label(RichText::new(err).size(TEXT_MICRO).color(danger()));
        }
        let ai_info = self.ai_generated.as_ref().map(|data| AiInspectorInfo {
            pattern_name: data.flow.pattern.name.clone(),
            summary: data.draft.understanding.summary.clone(),
            fields: data
                .draft
                .understanding
                .fields
                .iter()
                .map(|field| (field.field.clone(), field.value.clone()))
                .collect(),
            steps: data.steps.clone(),
        });
        if let Some(info) = ai_info {
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);
            ui.label(
                RichText::new(&info.pattern_name)
                    .size(TEXT_BODY_MEDIUM)
                    .strong()
                    .color(text()),
            );
            ui.label(RichText::new(&info.summary).size(TEXT_MICRO).color(muted()));
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                for (key, value) in info.fields.iter().take(8) {
                    let label = format!("{key}: {value}");
                    if label.len() <= 30 {
                        pill(ui, &label, crate::spectrum::info());
                    }
                }
            });
            ui.add_space(6.0);
            let uv_panel_top = ui.cursor().top();
            section_label(ui, "Manual UV seams & packing");
            let uv_summary = self.ai_generated.as_ref().map(|data| {
                (
                    data.retopo.uv_layout.island_count,
                    data.retopo.uv_layout.seam_cut_edges,
                    data.uv_overlap.overlap_free,
                    data.uv_overlap.overlapping_pairs,
                )
            });
            let uv_doc_info = self
                .ai_uv_edit
                .as_ref()
                .map(|doc| (doc.undo.len(), doc.redo.len(), doc.manual_seams.len()));
            if let (
                Some((islands, cuts, overlap_free, overlap_pairs)),
                Some((undo_len, redo_len, seams)),
            ) = (uv_summary, uv_doc_info)
            {
                ui.label(
                    RichText::new(format!(
                        "{islands} island(s) · {seams} manual seam(s) · {cuts} seam cut(s)"
                    ))
                    .size(TEXT_MICRO)
                    .color(muted()),
                );
                ui.horizontal_wrapped(|ui| {
                    let (badge, color) = if overlap_free {
                        ("Overlap-free", success())
                    } else {
                        ("Overlap detected", danger())
                    };
                    pill(ui, badge, color);
                    ui.label(
                        RichText::new(format!("{overlap_pairs} overlapping pair(s)"))
                            .size(TEXT_MICRO)
                            .color(if overlap_free { faint() } else { danger() }),
                    );
                });
                ui.horizontal(|ui| {
                    if icon_button(ui, "undo-2", "Undo UV edit", false, undo_len > 0).clicked() {
                        if let Some(doc) = self.ai_uv_edit.as_mut() {
                            doc.undo();
                        }
                        self.ai_sync_uv();
                    }
                    if icon_button(ui, "redo-2", "Redo UV edit", false, redo_len > 0).clicked() {
                        if let Some(doc) = self.ai_uv_edit.as_mut() {
                            doc.redo();
                        }
                        self.ai_sync_uv();
                    }
                    if action_button(ui, "rotate-ccw", "Repack", false, true).clicked() {
                        if let Some(doc) = self.ai_uv_edit.as_mut() {
                            doc.repack();
                        }
                        self.ai_sync_uv();
                    }
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new("Islands (select to transform)")
                        .size(TEXT_MICRO)
                        .color(faint()),
                );
                let rows: Vec<String> = (0..islands)
                    .map(
                        |island| match self.ai_uv_edit.as_ref().map(|doc| doc.island_transform(island)) {
                            Some(t) => format!(
                                "Island {island} · move ({:+.2}, {:+.2}) · rot {:.0}° · scale {:.2}",
                                t.offset[0], t.offset[1], t.rotation_deg, t.scale
                            ),
                            None => format!("Island {island}"),
                        },
                    )
                    .collect();
                let mut island_clicked = None;
                egui::ScrollArea::vertical()
                    .id_salt("ai-uv-islands")
                    .max_height(70.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (island, label) in rows.iter().enumerate() {
                            let selected = self.ai_uv_selected_island == island;
                            if ui
                                .selectable_label(selected, RichText::new(label).size(TEXT_MICRO))
                                .clicked()
                            {
                                island_clicked = Some(island);
                            }
                        }
                    });
                if let Some(island) = island_clicked {
                    self.ai_uv_selected_island = island;
                }
                let selected_island = self.ai_uv_selected_island.min(islands.saturating_sub(1));
                if islands > 0 {
                    ui.label(
                        RichText::new(format!("Selected island {selected_island}"))
                            .size(TEXT_MICRO)
                            .color(faint()),
                    );
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Move U").size(TEXT_MICRO).color(muted()));
                        ui.add(
                            egui::DragValue::new(&mut self.ai_island_du)
                                .speed(0.01)
                                .range(-1.0..=1.0),
                        );
                        ui.label(RichText::new("V").size(TEXT_MICRO).color(muted()));
                        ui.add(
                            egui::DragValue::new(&mut self.ai_island_dv)
                                .speed(0.01)
                                .range(-1.0..=1.0),
                        );
                        if action_button(ui, "move", "Move", false, true).clicked() {
                            if let Some(doc) = self.ai_uv_edit.as_mut() {
                                let _ = doc.move_island(
                                    selected_island,
                                    self.ai_island_du,
                                    self.ai_island_dv,
                                    islands,
                                );
                            }
                            self.ai_sync_uv();
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Rotate").size(TEXT_MICRO).color(muted()));
                        ui.add(
                            egui::DragValue::new(&mut self.ai_island_rot_deg)
                                .speed(1.0)
                                .range(-180.0..=180.0)
                                .suffix("°"),
                        );
                        if action_button(ui, "rotate-3d", "Rotate", false, true).clicked() {
                            if let Some(doc) = self.ai_uv_edit.as_mut() {
                                let _ = doc.rotate_island(
                                    selected_island,
                                    self.ai_island_rot_deg,
                                    islands,
                                );
                            }
                            self.ai_sync_uv();
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Scale").size(TEXT_MICRO).color(muted()));
                        ui.add(
                            egui::DragValue::new(&mut self.ai_island_scale)
                                .speed(0.01)
                                .range(0.1..=3.0),
                        );
                        if action_button(ui, "maximize-2", "Scale", false, true).clicked() {
                            if let Some(doc) = self.ai_uv_edit.as_mut() {
                                let _ = doc.scale_island(
                                    selected_island,
                                    self.ai_island_scale,
                                    islands,
                                );
                            }
                            self.ai_sync_uv();
                        }
                    });
                }
                ui.add(
                    egui::Label::new(
                        RichText::new("Click an edge in the atlas, or in the 3D view on the Simulate or Retopo step, to mark or unmark a manual seam.")
                            .size(TEXT_MICRO)
                            .color(faint()),
                    )
                    .wrap(),
                );
            }
            let uv_panel_bottom = ui.cursor().top();
            if self.headless_ui.as_deref() == Some("generate-uv-edit")
                && self.headless_scroll_offset == 0.0
            {
                self.headless_scroll_offset = (uv_panel_top - top_bar_height() - 16.0).max(0.0);
            } else if self.headless_ui.as_deref() == Some("generate-retopo")
                && self.headless_scroll_offset == 0.0
            {
                self.headless_scroll_offset = (uv_panel_bottom - top_bar_height() - 2.0).max(0.0);
            }
            ui.add_space(6.0);
            section_label(ui, "Pipeline steps");
            for (index, step) in info.steps.iter().enumerate() {
                let selected = self.ai_step == step.id;
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
                let painter = ui.painter();
                let fill = if selected {
                    alpha(brand(), 26)
                } else if response.hovered() {
                    surface_3()
                } else {
                    surface_2()
                };
                painter.rect_filled(rect, CornerRadius::same(6), fill);
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(6),
                    Stroke::new(1.0_f32, if selected { brand() } else { line() }),
                    StrokeKind::Inside,
                );
                draw_icon(
                    painter,
                    Rect::from_center_size(
                        Pos2::new(rect.left() + 16.0, rect.center().y),
                        Vec2::splat(13.0),
                    ),
                    ai_step_icon(&step.id),
                    if step.status == "ready" {
                        crate::spectrum::info()
                    } else {
                        success()
                    },
                    1.5,
                );
                painter.text(
                    Pos2::new(rect.left() + 30.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    format!("{}. {}", index + 1, step.label),
                    FontId::new(12.0, FontFamily::Proportional),
                    if selected { text() } else { muted() },
                );
                painter.text(
                    Pos2::new(rect.right() - 8.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    if step.status == "ready" { "ready" } else { "" },
                    FontId::new(10.5, FontFamily::Monospace),
                    if step.status == "ready" {
                        crate::spectrum::info()
                    } else {
                        faint()
                    },
                );
                let response = response.on_hover_text(&step.summary);
                if response.clicked() {
                    action_step = Some(step.id.clone());
                }
                ui.add_space(3.0);
            }
            ui.add_space(4.0);
            section_label(ui, "Export files");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.ai_export_dir).desired_width(172.0));
                if action_button(ui, "download", "Export", true, !self.ai_running).clicked() {
                    export_clicked = true;
                }
            });
            ui.label(
                RichText::new("Writes pattern, textured retopo OBJ+MTL+PNG, garment OBJ, FBX, glTF, GLB, and texture PNG.")
                    .size(TEXT_MICRO)
                    .color(faint()),
            );
            if !self.ai_export_status.is_empty() {
                let failed = self.ai_export_status.starts_with("Export failed");
                ui.label(
                    RichText::new(&self.ai_export_status)
                        .size(TEXT_MICRO)
                        .color(if failed { danger() } else { success() }),
                );
            }
        }
        if let Some(step) = action_step {
            self.ai_step = step;
            self.ai_preview_dirty = true;
        }
        if start_generate {
            self.start_ai_generate();
        }
        if export_clicked {
            let _ = self.export_ai_outputs();
        }
    }

    fn draw_ai_studio(&mut self, ui: &mut Ui, _avail: Vec2) {
        self.ensure_ai_textures(ui.ctx());
        let mut action_step: Option<String> = None;
        let mut start_generate = false;
        egui::Frame::new()
            .fill(bg())
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if self.ai_generated.is_none() {
                    let (rect, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), ui.available_height().max(240.0)),
                        Sense::hover(),
                    );
                    let button_rect = Rect::from_center_size(
                        Pos2::new(rect.center().x, rect.center().y + 92.0),
                        Vec2::new(210.0, 36.0),
                    );
                    let button_clicked = ui
                        .put(button_rect, ai_primary_button("Generate garment", !self.ai_running))
                        .clicked();
                    let painter = ui.painter();
                    painter.rect_filled(rect, CornerRadius::same(8), surface_2());
                    painter.rect_stroke(
                        rect,
                        CornerRadius::same(8),
                        Stroke::new(1.0_f32, line()),
                        StrokeKind::Inside,
                    );
                    draw_icon(
                        painter,
                        Rect::from_center_size(
                            Pos2::new(rect.center().x, rect.center().y - 54.0),
                            Vec2::splat(30.0),
                        ),
                        "sparkles",
                        brand(),
                        1.5,
                    );
                    painter.text(
                        Pos2::new(rect.center().x, rect.center().y - 18.0),
                        Align2::CENTER_CENTER,
                        "AI Studio - offline garment pipeline",
                        FontId::new(22.0, FontFamily::Proportional),
                        text(),
                    );
                    painter.text(
                        Pos2::new(rect.center().x, rect.center().y + 16.0),
                        Align2::CENTER_CENTER,
                        "Enter a prompt or a front/back sketch path in the inspector, then Generate.",
                        FontId::new(13.0, FontFamily::Proportional),
                        muted(),
                    );
                    painter.text(
                        Pos2::new(rect.center().x, rect.center().y + 40.0),
                        Align2::CENTER_CENTER,
                        "Runs locally: pattern -> sew -> simulate -> retopo -> UV -> texture -> export.",
                        FontId::new(12.0, FontFamily::Proportional),
                        faint(),
                    );
                    if button_clicked {
                        start_generate = true;
                    }
                    if self.ai_running {
                        painter.text(
                            Pos2::new(rect.center().x, rect.center().y + 128.0),
                            Align2::CENTER_CENTER,
                            "Generating offline...",
                            FontId::new(12.0, FontFamily::Proportional),
                            warning(),
                        );
                    }
                    return;
                }
                let Some(data) = self.ai_generated.as_ref() else {
                    return;
                };
                let selected_step = data
                    .steps
                    .iter()
                    .find(|step| step.id == self.ai_step)
                    .or_else(|| data.steps.first());
                let step_id = selected_step.map(|step| step.id.clone()).unwrap_or_default();
                let step_label = selected_step
                    .map(|step| step.label.clone())
                    .unwrap_or_default();
                let step_summary = selected_step
                    .map(|step| step.summary.clone())
                    .unwrap_or_default();
                let step_status = selected_step
                    .map(|step| step.status.clone())
                    .unwrap_or_default();
                let step_metrics = selected_step
                    .map(|step| step.metrics.clone())
                    .unwrap_or_default();
                let step_icon = ai_step_icon(&step_id);
                egui::Frame::new()
                    .fill(surface_2())
                    .stroke(Stroke::new(1.0_f32, line()))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            draw_icon(
                                ui.painter(),
                                Rect::from_min_size(ui.cursor().min, Vec2::splat(18.0)),
                                step_icon,
                                brand(),
                                1.5,
                            );
                            ui.add_space(22.0);
                            ui.label(
                                RichText::new(format!("AI Studio / {step_label}"))
                                    .size(TEXT_BODY_LARGE)
                                    .strong()
                                    .color(text()),
                            );
                            ui.add_space(6.0);
                            if step_status == "ready" {
                                pill(ui, "EXPORT READY", info());
                            } else {
                                pill(ui, "DONE", success());
                            }
                            ui.label(
                                RichText::new(format!(
                                    "{} ms total | {} quad(s) at {:.1} mm | UV {} island(s)",
                                    data.total_ms.round(),
                                    data.retopo.quads.len(),
                                    data.retopo.mean_edge_mm,
                                    data.retopo.uv_layout.island_count
                                ))
                                .size(TEXT_MICRO)
                                .color(faint()),
                            );
                        });
                        ui.add_space(2.0);
                        ui.label(RichText::new(&step_summary).size(TEXT_CAPTION).color(muted()));
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            for step in &data.steps {
                                let selected = step.id == self.ai_step;
                                let title = format!("{}. {}", AI_STEP_IDS.iter().position(|id| *id == step.id).map(|i| i + 1).unwrap_or(0), step.label);
                                if ui.selectable_label(selected, RichText::new(title).size(TEXT_MICRO)).clicked() {
                                    action_step = Some(step.id.clone());
                                }
                            }
                        });
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            for metric in &step_metrics {
                                let text = format!("{}: {}", metric.label, metric.value);
                                pill(ui, &text, info());
                            }
                        });
                    });
                ui.add_space(10.0);
                let strip_h = 112.0;
                let preview_h = (ui.available_height() - strip_h - 10.0).max(220.0);
                let preview_size = Vec2::new(ui.available_width(), preview_h);
                let (rect, preview_response) = ui.allocate_exact_size(preview_size, Sense::click());
                ai_preview_content(
                    ui,
                    rect,
                    data,
                    &step_id,
                    self.ai_texture_handle.as_ref(),
                    self.ai_preview_texture.as_ref(),
                    &self.ai_export_dir,
                );
                ui.add_space(10.0);
                if let Some(clicked) = ai_thumb_strip(
                    ui,
                    data,
                    self.ai_texture_handle.as_ref(),
                    &step_id,
                    strip_h,
                ) {
                    action_step = Some(clicked);
                }
                if preview_response.clicked() {
                    if let Some(pos) = preview_response.interact_pointer_pos() {
                        if step_id == "uv" {
                            self.ai_pick_uv_at(pos, rect);
                        } else if step_id == "retopo" || step_id == "simulate" {
                            let inner = rect.shrink(6.0);
                            let image_rect = fit_rect_in(
                                inner,
                                AI_PREVIEW_SIZE[0] as f32 / AI_PREVIEW_SIZE[1] as f32,
                            );
                            self.ai_pick_seam_3d(pos, image_rect);
                        }
                    }
                }
            });
        if let Some(step) = action_step {
            self.ai_step = step;
            self.ai_preview_dirty = true;
        }
        if start_generate {
            self.start_ai_generate();
        }
    }

    /// Pixel size of the 3D viewport for a window of `width` x `height` logical points.
    pub fn viewport_pixel_size(&self, width: u32, height: u32) -> Option<[u32; 2]> {
        let w = width as f32;
        let h = height as f32;
        let central_w = (w - rail_width() - inspector_width()).max(0.0);
        let view_h = (h - top_bar_height() - bottom_bar_height() - timeline_height()).max(0.0);
        match self.mode {
            ViewMode::Studio => {
                let w2d = (central_w * studio_split()).floor();
                let w3d = (central_w - w2d).floor();
                Some([w3d.max(1.0) as u32, view_h.max(1.0) as u32])
            }
            ViewMode::View3d => Some([central_w.max(1.0) as u32, view_h.max(1.0) as u32]),
            ViewMode::View2d | ViewMode::Ai => None,
        }
    }

    /// Run the simulation synchronously for headless screenshots.
    pub fn prepare_headless(
        &mut self,
        width: u32,
        height: u32,
        mode: ViewMode,
        frame_select: FrameSelect,
        headless: &HeadlessSettings,
    ) -> Result<(), String> {
        self.headless = true;
        self.mode = mode;
        if let Some(fabric) = headless.fabric {
            self.settings.fabric = fabric;
        }
        if let Some(value) = headless.wind_speed {
            self.settings.wind_speed_m_s = value;
        }
        if let Some(value) = headless.wind_gust {
            self.settings.wind_gust_m_s = value;
        }
        if let Some(value) = headless.wind_direction_deg {
            self.settings.wind_direction_deg = value;
        }
        if let Some(value) = headless.pressure_pa {
            self.settings.pressure_pa = value;
            self.settings.pressure_selected_only = false;
        }
        if let Some(pieces) = &headless.pressure_pieces {
            self.settings.pressure_piece_ids = pieces.clone();
            self.settings.pressure_selected_only = false;
        }
        if let Some(value) = headless.body_size {
            self.settings.body_size = value;
        }
        if let Some(value) = headless.body_pose {
            self.settings.body_pose = value;
        }
        if let Some(value) = headless.self_collision {
            self.settings.self_collision = value;
        }
        if let Some(value) = headless.layer_gap_mm {
            self.settings.layer_gap_mm = value;
        }
        if let Some(value) = headless.avatar_measurements {
            self.settings.avatar_measurements = Some(value);
        }
        if let Some(value) = headless.pose_blend {
            self.settings.pose_blend = Some(value);
        }
        if let Some(value) = &headless.imported_avatar {
            self.settings.imported_avatar = Some(value.clone());
        }
        if let Some(value) = headless.show_avatar {
            self.show_avatar = value;
        }
        if !headless.piece_fabrics.is_empty() {
            self.settings.piece_fabrics = headless.piece_fabrics.clone();
        }
        if let Some(value) = headless.pressure_mode {
            self.settings.pressure_mode = value;
        }
        if let Some(value) = headless.solver {
            self.settings.solver = value;
        }
        if let Some(preset) = headless.camera_preset {
            self.camera.apply_preset(preset);
        }
        if let Some(value) = headless.orthographic {
            self.camera.orthographic = value;
        }
        if let Some(value) = headless.fit_to_garment {
            self.fit_to_garment = value;
        }
        if let Some(value) = headless.lighting {
            self.lighting = value;
        }
        if let Some(value) = headless.background {
            self.background = value;
        }
        if let Some(value) = headless.floor_style {
            self.floor_style = value;
        }
        if let Some(overlays) = &headless.overlays {
            self.show_selection = false;
            self.show_seams = false;
            self.show_pins = false;
            self.show_tacks = false;
            self.show_collision = false;
            self.show_wireframe = false;
            self.show_measurements = false;
            for name in overlays {
                match name.trim().to_ascii_lowercase().as_str() {
                    "all" => {
                        self.show_selection = true;
                        self.show_seams = true;
                        self.show_pins = true;
                        self.show_tacks = true;
                        self.show_collision = true;
                        self.show_wireframe = true;
                        self.show_measurements = true;
                    }
                    "none" => {}
                    "selection" | "selected" => self.show_selection = true,
                    "seams" | "seam" => self.show_seams = true,
                    "pins" | "pin" => self.show_pins = true,
                    "tacks" | "tack" => self.show_tacks = true,
                    "collision" | "collisions" => self.show_collision = true,
                    "wireframe" | "wire" => self.show_wireframe = true,
                    "measurements" | "readout" => self.show_measurements = true,
                    _ => {}
                }
            }
        }
        if let Some(index) = headless.selected_piece {
            self.selected_piece = Some(index);
        }
        if let Some(frames) = headless.turntable_frames {
            self.turntable_frames = frames.clamp(1, 240);
        }
        if let Some(dir) = &headless.turntable_dir {
            self.turntable_dir = dir.display().to_string();
        }
        self.headless_ui = headless.ui_demo.clone();
        if let Some(demo) = headless
            .ui_demo
            .as_deref()
            .filter(|demo| demo.starts_with("generate"))
        {
            self.mode = ViewMode::Ai;
            self.ai_steps_override = headless.steps;
            if let Some(prompt) = &headless.design_prompt {
                self.ai_prompt = prompt.clone();
            }
            if let Some(sketch) = &headless.design_sketch {
                self.ai_sketch = sketch.clone();
            }
            self.ai_target_edge = 30.0;
            self.ai_texture_size = 512;
            self.ai_texture_pattern = FabricPattern::DenimTwill;
            self.ai_fit_iterations = 0;
            self.ai_step = ai_step_for_demo(demo).to_owned();
            let demo_step = self.ai_step.clone();
            self.generate_ai_sync()
                .map_err(|err| format!("headless AI generation failed: {err}"))?;
            self.ai_step = demo_step;
            if demo == "generate-uv-edit" {
                self.ai_apply_demo_uv_edit();
            }
            self.ai_preview_dirty = true;
            self.sync_layer_settings();
            self.headless_scroll_offset = 0.0;
            return Ok(());
        }
        if matches!(
            headless.ui_demo.as_deref(),
            Some("layers") | Some("multilayer") | Some("multi-layer")
        ) {
            self.pattern = create_pattern(TemplateKind::Stack, None);
            self.result = None;
            self.frames.clear();
            self.current_frame = 0;
            self.selected_piece = Some(0);
            self.view.initialized = false;
        }
        if headless.ui_demo.as_deref() == Some("grading") {
            self.pattern = create_pattern(TemplateKind::Panel, None);
            self.result = None;
            self.frames.clear();
            self.current_frame = 0;
            self.selected_piece = Some(0);
            self.selected_sewing = None;
            self.view.initialized = false;
        }
        if headless.ui_demo.as_deref() == Some("pattern-markings") {
            self.pattern = create_pattern(TemplateKind::Panel, None);
            self.result = None;
            self.frames.clear();
            self.current_frame = 0;
            self.selected_piece = Some(0);
            self.selected_sewing = None;
            self.selected_vertex = None;
            self.view.initialized = false;
            self.apply_demo_markings();
        }
        if matches!(
            headless.ui_demo.as_deref(),
            Some("trim")
                | Some("blocks")
                | Some("rig")
                | Some("rig-ik")
                | Some("rig-ik-drag")
                | Some("rig-clips")
                | Some("rig-paint")
                | Some("dart-pleat")
        ) {
            self.pattern = create_pattern(TemplateKind::Ensemble, None);
            self.result = None;
            self.frames.clear();
            self.current_frame = 0;
            self.selected_piece = Some(0);
            self.selected_sewing = None;
            self.view.initialized = false;
        }
        if headless.ui_demo.as_deref() == Some("trim") {
            self.trim_form = TrimForm {
                kind: TrimKind::Button,
                piece: "shirt_front".to_owned(),
                line_edge: true,
                edge: "button_placket".to_owned(),
                name: "Placket buttons".to_owned(),
                spacing: 70.0,
                size: 17.0,
                offset: 0.0,
                start: 0.0,
                material: FabricKind::Leather,
                hole_x: 0.0,
                hole_y: 190.0,
                hole_angle: 0.0,
                hole_length: 22.0,
            };
        }
        if headless.ui_demo.as_deref() == Some("blocks") {
            self.block_kind = BlockKind::Bodice;
            self.block_size = BlockSize::M;
            let seam_refs: Vec<(String, String)> = self
                .pattern
                .pieces
                .iter()
                .flat_map(|piece| {
                    piece
                        .seam_lines
                        .iter()
                        .map(move |seam| (piece.id.clone(), seam.id.clone()))
                })
                .collect();
            if seam_refs.len() >= 2 {
                let _ = sew_seams(
                    &mut self.pattern,
                    &seam_refs[0].0,
                    &seam_refs[0].1,
                    &seam_refs[1].0,
                    &seam_refs[1].1,
                    Some("Any seam pair"),
                    false,
                );
            }
        }
        if matches!(
            headless.ui_demo.as_deref(),
            Some("rig") | Some("rig-clips") | Some("rig-paint")
        ) {
            self.block_kind = BlockKind::Bodice;
            self.block_size = BlockSize::M;
        }
        if headless.ui_demo.as_deref() == Some("fabric-library") {
            self.fabric_search = "wool".to_owned();
        }
        if headless.ui_demo.as_deref() == Some("avatar-import") {
            self.avatar_import_path = "examples/avatar-rigged.glb".to_owned();
        }
        if headless.design_prompt.is_some() || headless.design_sketch.is_some() {
            if let Some(prompt) = &headless.design_prompt {
                self.design_prompt = prompt.clone();
            }
            if let Some(sketch) = &headless.design_sketch {
                self.design_sketch = sketch.clone();
            }
            self.generate_design_draft();
            if let Some(err) = self.design_error.clone() {
                return Err(format!("headless design draft failed: {err}"));
            }
            self.status_message =
                "Design draft ready. Review it, accept, edit, or discard before simulating."
                    .to_owned();
            let _ = (width, height);
            return Ok(());
        }
        if headless.ui_demo.as_deref() == Some("sewing-timing") {
            if let Some(rel) = self.pattern.sewing.first().map(|rel| rel.id.clone()) {
                let before = self.pattern.clone();
                if set_sewing_timing(&mut self.pattern, &rel, Some(2), Some(10)).is_err() {
                    self.pattern = before;
                }
            }
            if let Some(pin) = self.pattern.pins.first_mut() {
                pin.release_step = Some(5);
            }
            if let Some(tack) = self.pattern.tacks.first_mut() {
                tack.release_step = Some(7);
            }
        }
        if headless.ui_demo.as_deref() == Some("dart") {
            let piece_id = self.pattern.pieces.first().map(|p| p.id.clone());
            if let Some(piece_id) = piece_id {
                let before = self.pattern.clone();
                if add_dart(
                    &mut self.pattern,
                    &piece_id,
                    "demo-dart",
                    "Waist dart",
                    PVec2::new(-240.0, 140.0),
                    PVec2::new(-262.0, 330.0),
                    PVec2::new(-218.0, 330.0),
                )
                .is_err()
                {
                    self.pattern = before;
                } else {
                    self.selected_piece = Some(0);
                    self.status_message =
                        "Dart tool: drag handles to edit apex and legs, or set intake in the piece panel."
                            .to_owned();
                }
            }
        }
        if matches!(
            headless.ui_demo.as_deref(),
            Some("pattern") | Some("pattern-dialog")
        ) {
            if let Ok((pattern, _)) = import_pattern_file(
                Path::new("examples/patterns/muslin_sample_tee.svg"),
                &PatternImportOptions::default(),
            ) {
                self.pattern = pattern;
                self.selected_piece = Some(0);
                self.selected_sewing = None;
                self.view.initialized = false;
            }
            self.pattern_import_path = "examples/patterns/muslin_sample_tee.svg".to_owned();
            self.pattern_import_error = None;
            self.modal = Some(ModalKind::ImportPattern);
        }
        if headless.ui_demo.as_deref() == Some("layer-stack") {
            self.pattern = create_pattern(TemplateKind::Layered, None);
            self.selected_piece = Some(0);
            self.selected_sewing = None;
            self.view.initialized = false;
            self.settings.pressure_pa = 12.0;
            self.sync_layer_settings();
            apply_demo_layer_settings(&mut self.settings);
        }
        if headless.ui_demo.as_deref() == Some("motion") {
            self.pattern = create_pattern(TemplateKind::Tshirt, None);
            self.selected_piece = Some(0);
            self.selected_sewing = None;
            self.view.initialized = false;
            self.settings.body_motion = BodyMotion::Walk;
            self.settings.body_motion_cycles = 1;
        }
        self.sync_layer_settings();
        let mut config = self.sim_config_for(&self.pattern);
        if let Some(steps) = headless.steps {
            config.steps = steps.max(1);
        }
        if matches!(headless.ui_demo.as_deref(), Some("motion")) && headless.steps.is_none() {
            config.steps = config.steps.min(120);
        }
        if matches!(
            headless.ui_demo.as_deref(),
            Some("grading") | Some("motion-import")
        ) && headless.steps.is_none()
        {
            config.steps = config.steps.min(45);
        }
        if matches!(
            headless.ui_demo.as_deref(),
            Some("rig")
                | Some("rig-ik")
                | Some("rig-ik-drag")
                | Some("rig-clips")
                | Some("rig-paint")
                | Some("motion-import")
        ) {
            config.rig_animation = true;
            if headless.steps.is_none() {
                config.steps = config.steps.min(60);
            }
        }
        let mut frames = Vec::new();
        let result = simulate_with_frames(&self.pattern, &config, 30, |frame| {
            frames.push(frame.clone());
        })
        .map_err(|err| format!("headless simulation failed: {err}"))?;
        if frames.is_empty() {
            frames.push(SimulationFrame {
                step: result.summary.step_count,
                simulated_time_s: result.summary.simulated_time_s,
                positions_m: result.positions_m.clone(),
                body_positions_m: result
                    .avatar_mesh
                    .as_ref()
                    .and_then(|mesh| mesh.posed_vertices_at(result.summary.simulated_time_s).ok()),
            });
        }
        self.current_frame = match frame_select {
            FrameSelect::First => 0,
            FrameSelect::Mid => frames.len() / 2,
            FrameSelect::Last => frames.len() - 1,
        };
        self.frames = frames;
        self.fit_metrics = Some(critique(&self.pattern, &result, &result.config));
        self.result = Some(result);
        self.sim_status = SimStatus::Done;
        self.sim_stale = false;
        self.sim_error = None;
        self.selected_piece = Some(0);
        self.selected_sewing = if mode == ViewMode::View3d {
            Some(0)
        } else {
            None
        };
        self.selected_vertex = if mode == ViewMode::View2d {
            self.pattern.pieces.first().and_then(|piece| {
                let segment = piece
                    .outline
                    .segments
                    .iter()
                    .find(|seg| seg.id == "armhole_right")
                    .or_else(|| piece.outline.segments.last());
                segment.map(|seg| VertexSel {
                    piece: 0,
                    segment: Some(seg.id.clone()),
                    field: PointField::To,
                })
            })
        } else {
            None
        };
        self.status_message = format!(
            "Simulated '{}' in {:.2} s simulated time.",
            self.pattern.name,
            self.result
                .as_ref()
                .map(|r| r.summary.simulated_time_s)
                .unwrap_or(0.0)
        );
        if let Some(demo) = &headless.ui_demo {
            match demo.as_str() {
                "dart" => {
                    self.selected_piece = Some(0);
                    self.selected_sewing = None;
                    self.tool = Tool::Dart;
                }
                "sewing-timing" => {
                    self.selected_sewing = if self.pattern.sewing.is_empty() {
                        None
                    } else {
                        Some(0)
                    };
                }
                "sewing" => {
                    self.selected_sewing = if self.pattern.sewing.is_empty() {
                        None
                    } else {
                        Some(0)
                    };
                }
                "mismatch" => {
                    if let Some(relation) = self.pattern.sewing.first().cloned() {
                        if let Some(piece) = self
                            .pattern
                            .pieces
                            .iter()
                            .find(|piece| piece.id == relation.b.piece)
                        {
                            if let Some(segment_id) = piece
                                .seam_lines
                                .iter()
                                .find(|seam| seam.id == relation.b.seam)
                                .and_then(|seam| seam.segment_ids.first().cloned())
                            {
                                if let Some(segment_index) =
                                    piece.outline.segment_index(&segment_id)
                                {
                                    let end = piece.outline.segments[segment_index].geometry.to();
                                    let edited = PVec2::new(end.x + 26.0, end.y + 14.0);
                                    let _ = set_outline_point(
                                        &mut self.pattern,
                                        &relation.b.piece,
                                        Some(&segment_id),
                                        PointField::To,
                                        edited,
                                    );
                                    self.sim_stale = self.result.is_some();
                                    self.status_message = format!(
                                        "Live seam check: moved {}.{} point to ({:.0}, {:.0}) mm",
                                        relation.b.piece, segment_id, edited.x, edited.y
                                    );
                                }
                            }
                        }
                        self.selected_sewing = Some(0);
                    }
                }
                "trim" | "blocks" => {
                    self.selected_piece = self
                        .pattern
                        .pieces
                        .iter()
                        .position(|piece| piece.id == "shirt_front");
                    self.selected_sewing = None;
                }
                "grading" => {
                    let _ = self.apply_grade_nest(GradeSize::M, &GradeSize::ALL, 60.0);
                    self.selected_piece = Some(0);
                    self.headless_scroll_offset = 0.0;
                }
                "dart-pleat" => {
                    let dart_piece = self.pattern.pieces.iter().position(|piece| {
                        piece.internal_lines.iter().any(|line| line.dart.is_some())
                    });
                    self.selected_piece = dart_piece.or(Some(0));
                    let has_dart = self.selected_piece.is_some_and(|index| {
                        self.pattern.pieces.get(index).is_some_and(|piece| {
                            piece.internal_lines.iter().any(|line| line.dart.is_some())
                        })
                    });
                    if !has_dart {
                        let _ = self.add_default_dart_at_selected();
                    }
                    self.selected_sewing = None;
                    self.tool = Tool::Select;
                    self.headless_scroll_offset = 0.0;
                }
                "motion-import" => {
                    self.motion_path = "examples/motion/walk.bvh".to_owned();
                    self.motion_speed = 1.0;
                    self.motion_start_s = 0.0;
                    self.motion_sample_fps = 30.0;
                    let _ = self.load_motion_clip_from_path();
                    let _ = self.apply_loaded_motion_to_rig();
                    if self.motion_selected_rig_clip.is_empty() {
                        self.motion_selected_rig_clip = "walk".to_owned();
                    }
                    self.headless_scroll_offset = 0.0;
                }
                "rig" | "rig-ik" | "rig-ik-drag" | "rig-clips" | "rig-paint" => {
                    self.selected_piece = self
                        .pattern
                        .pieces
                        .iter()
                        .position(|piece| piece.id == "shirt_front");
                    self.selected_sewing = None;
                    if let Some(result) = self.result.as_mut() {
                        if let Some(rig) = result.rig.as_mut() {
                            if let Some(joint) = rig
                                .joints
                                .iter()
                                .position(|joint| joint.name == "left_forearm")
                            {
                                let target = rig.joints[joint].rest_position_m;
                                let _ = add_ik_handle(
                                    rig,
                                    "ik_hand_left",
                                    "left_forearm",
                                    [target[0] - 0.06, target[1] + 0.05, target[2]],
                                    None,
                                );
                                let _ = apply_ik_handle(rig, "ik_hand_left", Some("walk"));
                            }
                            let template = template_rig(rig);
                            let _ = retarget_clip(&template, "walk", rig, Some("walk_template"));
                            self.rig_source = Some(template);
                            self.rig_form.selected_handle = rig
                                .ik_handles
                                .first()
                                .map(|handle| handle.id.clone())
                                .unwrap_or_default();
                            if demo == "rig-clips" {
                                // Author a clip through the same core calls as the Rig panel.
                                let _ = create_clip(rig, "authored", &[0.0, 0.5]);
                                let _ = set_clip_key(
                                    rig,
                                    "authored",
                                    "left_forearm",
                                    0.0,
                                    [0.0, 0.0, 0.0, 1.0],
                                    None,
                                );
                                let _ = set_clip_key(
                                    rig,
                                    "authored",
                                    "left_forearm",
                                    0.5,
                                    [0.0, 0.0, 0.3827, 0.9239],
                                    None,
                                );
                                let _ =
                                    set_clip_easing(rig, "authored", 0.0, ClipEasing::EaseInOut);
                                self.rig_form.clip_name = "authored".to_owned();
                                self.rig_form.key_joint = rig
                                    .joints
                                    .iter()
                                    .position(|joint| joint.name == "left_forearm")
                                    .unwrap_or(0);
                                self.rig_form.key_time = 0.5;
                                self.rig_form.easing_time = 0.0;
                                self.rig_form.delete_key_time = 0.25;
                            }
                            if demo == "rig-paint" {
                                // One real brush stroke through paint_skin_weights on
                                // the cloth vertex nearest the left_forearm joint.
                                let positions = result.positions_m.clone();
                                let joint_index = rig
                                    .joints
                                    .iter()
                                    .position(|joint| joint.name == "left_forearm")
                                    .unwrap_or(0);
                                let rest = rig.joints[joint_index].rest_position_m;
                                let target = Vec3::new(rest[0], rest[1], rest[2]);
                                if let Some(nearest) = positions
                                    .iter()
                                    .min_by(|a, b| {
                                        a.distance(target).total_cmp(&b.distance(target))
                                    })
                                    .copied()
                                {
                                    let centre = [nearest.x, nearest.y, nearest.z];
                                    if let Ok(report) = paint_skin_weights(
                                        rig,
                                        &positions,
                                        "left_forearm",
                                        centre,
                                        0.12,
                                        0.6,
                                        "smooth",
                                    ) {
                                        self.rig_form.paint_status = format_paint_report(&report);
                                    }
                                }
                                self.rig_form.paint_joint = "left_forearm".to_owned();
                                self.rig_form.paint_radius = 0.12;
                                self.rig_form.paint_strength = 0.6;
                                self.rig_form.paint_falloff = "smooth".to_owned();
                                self.rig_form.paint_mode = true;
                                self.rig_paint_before = Some(rig.clone());
                            }
                        }
                        let _ = result.validate();
                    }
                    if demo == "rig-ik" || demo == "rig-ik-drag" {
                        self.setup_rig_ik_demo(demo == "rig-ik-drag");
                    }
                }
                "export-dialog" | "export-retopo" => {
                    self.export_format = if demo == "export-retopo" {
                        self.export_retopo_quads = "1200".to_owned();
                        ExportFormat::Retopo
                    } else {
                        ExportFormat::Glb
                    };
                    self.modal = Some(ModalKind::ExportObj);
                    self.modal_path = self
                        .pattern_path
                        .as_ref()
                        .map(|p| {
                            p.with_extension(self.export_format.extension())
                                .display()
                                .to_string()
                        })
                        .unwrap_or_else(|| format!("tshirt.{}", self.export_format.extension()));
                }
                "tack-drag" => self.demo_handle_drag(DragKind::TackA),
                "pleat-start-drag" => self.demo_handle_drag(DragKind::PleatStart),
                "pleat-drag" | "pleat-end-drag" => self.demo_handle_drag(DragKind::PleatEnd),
                "measurements" => self.selected_piece = Some(0),
                "studio" => {
                    self.selected_piece = Some(0);
                    self.show_selection = true;
                    self.show_seams = true;
                    self.show_pins = true;
                    self.show_tacks = true;
                }
                "studio-overlays" => {
                    self.selected_piece = Some(0);
                    self.camera.apply_preset(CameraPreset::Front);
                    self.show_selection = true;
                    self.show_seams = true;
                    self.show_pins = true;
                    self.show_tacks = true;
                    self.show_collision = true;
                    self.show_wireframe = true;
                    self.show_measurements = true;
                }
                "validation" => {
                    // Make a real invalid edit through the pattern data: collapse the first
                    // outline segment to zero length so the validator names the piece and segment.
                    if let Some(piece) = self.pattern.pieces.first_mut() {
                        let start = piece.outline.start;
                        if let Some(segment) = piece.outline.segments.first_mut() {
                            segment.geometry = SegmentGeometry::Line { to: start };
                        }
                    }
                    self.selected_piece = Some(0);
                    self.selected_vertex = self.pattern.pieces.first().and_then(|piece| {
                        piece.outline.segments.first().map(|segment| VertexSel {
                            piece: 0,
                            segment: Some(segment.id.clone()),
                            field: PointField::To,
                        })
                    });
                    self.refresh_validation();
                    self.sim_stale = self.result.is_some();
                    self.status_message =
                        "Validation issue highlighted on the offending piece and segment."
                            .to_owned();
                }
                "library" => {
                    self.library_dir = default_library_dir();
                    self.library_name = self.pattern.name.clone();
                    self.refresh_library();
                    self.modal = Some(ModalKind::Library);
                }
                "save-as" => {
                    self.modal = Some(ModalKind::Save);
                    self.modal_path = self
                        .pattern_path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "my-pattern.muslin".to_owned());
                    self.library_name = self.pattern.name.clone();
                }
                "auto-fit" => {
                    // Re-size the pattern with the real auto-fit loop and show the resulting
                    // fit readout and pattern.
                    let fit_config = SimConfig {
                        steps: config.steps.min(80),
                        ..config.clone()
                    };
                    let outcome = auto_fit_pattern(
                        &self.pattern,
                        &AutoFitOptions {
                            max_iterations: 1,
                            sim: fit_config,
                        },
                    )
                    .map_err(|err| format!("headless auto-fit failed: {err}"))?;
                    self.pattern = outcome.pattern;
                    self.push_history();
                    self.dirty = true;
                    self.refresh_validation();
                    let result = outcome.result;
                    self.frames.clear();
                    self.current_frame = 0;
                    self.fit_metrics = Some(critique(&self.pattern, &result, &result.config));
                    self.frames.push(SimulationFrame {
                        step: result.summary.step_count,
                        simulated_time_s: result.summary.simulated_time_s,
                        positions_m: result.positions_m.clone(),
                        body_positions_m: result.avatar_mesh.as_ref().and_then(|mesh| {
                            mesh.posed_vertices_at(result.summary.simulated_time_s).ok()
                        }),
                    });
                    self.selected_piece = Some(0);
                    self.selected_sewing = None;
                    self.sim_status = SimStatus::Done;
                    self.sim_stale = false;
                    self.status_message = format!(
                        "Auto-fit kept iteration {}: fit score {:.1}/100 ({}).",
                        outcome.fit_report.best_iteration,
                        outcome.fit_report.best_fit_score,
                        if outcome.fit_report.best_fit_ok {
                            "within target"
                        } else {
                            "best available"
                        }
                    );
                    self.result = Some(result);
                }
                "dirty" => {
                    self.dirty = true;
                    self.pending_action = Some(PendingAction::New(TemplateKind::Tshirt));
                    self.modal = Some(ModalKind::ConfirmDiscard);
                }
                "run-link-short" => {
                    // UI demo state: sample short link and history rows (not measurements).
                    self.modal = Some(ModalKind::RunLink);
                    self.modal_path = "#run=v3p.demo".to_owned();
                    self.share_base = "http://127.0.0.1:8787".to_owned();
                    self.share_short_url = "http://127.0.0.1:8787/5k2m9x7q1abz4".to_owned();
                    self.share_short_msg = "Created short link http://127.0.0.1:8787/5k2m9x7q1abz4 (36 characters) for the sample run link; copied to the clipboard. The long link above is still the offline fallback.".to_owned();
                    self.share_history = vec![
                        crate::share_links::history_entry(
                            "run",
                            "http://127.0.0.1:8787/5k2m9x7q1abz4",
                            true,
                            "http://127.0.0.1:8787",
                            "5k2m9x7q1abz4",
                            "Sample rig",
                            36000,
                            "short run link",
                        ),
                        crate::share_links::history_entry(
                            "run",
                            "http://example.test/muslin/#run=v3p.sample",
                            false,
                            "",
                            "",
                            "Sample rig",
                            5200,
                            "long run link",
                        ),
                    ];
                    self.share_history_msg =
                        "History loaded from the demo state (sample rows).".to_owned();
                    self.share_state_loaded = true;
                }
                _ => {}
            }
        }
        if let (Some(format), Some(path)) = (&headless.export_format, &headless.export_path) {
            let format: ExportFormat = format.parse()?;
            self.export_to(format, path)?;
        }
        let _ = (width, height);
        Ok(())
    }

    /// Render the first 3D viewport image and upload it as an egui texture (headless path).
    pub fn prerender_viewport(&mut self, ctx: &egui::Context, px: [u32; 2]) -> Result<(), String> {
        self.headless = true;
        let renderer = match &self.viewport_renderer {
            Some(Ok(renderer)) => renderer,
            _ => {
                let created = ViewportRenderer::new()
                    .map_err(|err| format!("creating wgpu renderer: {err}"))?;
                self.viewport_adapter = created.adapter_description();
                self.viewport_renderer = Some(Ok(created));
                match self.viewport_renderer.as_ref() {
                    Some(Ok(renderer)) => renderer,
                    _ => return Err("wgpu renderer missing".to_owned()),
                }
            }
        };
        let rgba = self.render_viewport_rgba(renderer, px)?;
        let image =
            egui::ColorImage::from_rgba_unmultiplied([px[0] as usize, px[1] as usize], &rgba);
        let handle = ctx.load_texture("muslin-viewport", image, TextureOptions::LINEAR);
        self.viewport_texture = Some(handle);
        self.viewport_texture_size = px;
        self.viewport_error = None;
        self.viewport_dirty = false;
        Ok(())
    }

    fn viewport_settings(&self, px: [u32; 2]) -> RenderSettings {
        let result = self.result.as_ref();
        RenderSettings {
            width: px[0],
            height: px[1],
            camera: self.camera,
            show_avatar: self.show_avatar,
            show_floor: self.show_floor,
            body_size: result.map(|r| r.config.body_size).unwrap_or_default(),
            body_pose: result.map(|r| r.config.body_pose).unwrap_or_default(),
            avatar_measurements: result
                .and_then(|r| r.config.avatar_measurements)
                .or(self.settings.avatar_measurements),
            pose_blend: result
                .and_then(|r| r.config.pose_blend)
                .or(self.settings.pose_blend),
            imported_avatar: result
                .and_then(|r| r.config.imported_avatar.clone())
                .or_else(|| self.settings.imported_avatar.clone()),
            fabric: Some(self.settings.fabric),
            piece_fabrics: self.settings.piece_fabrics.clone(),
            lighting: self.lighting,
            background: self.background,
            floor_style: self.floor_style,
            fit_to_garment: self.fit_to_garment,
            selected_piece: self.selected_piece,
            show_selection: self.show_selection,
            show_seams: self.show_seams,
            show_pins: self.show_pins,
            show_tacks: self.show_tacks,
            show_collision: self.show_collision,
            show_wireframe: self.show_wireframe,
            show_measurements: false,
            ground_y_m: result.map(|r| r.config.ground_y_m as f32).unwrap_or(0.0),
        }
    }

    fn render_viewport_rgba(
        &self,
        renderer: &ViewportRenderer,
        px: [u32; 2],
    ) -> Result<Vec<u8>, String> {
        let result = self.result.as_ref();
        let settings = self.viewport_settings(px);
        let preview_positions = self.rig_preview_pose.as_ref().map(|pose| {
            if result
                .map(|r| pose.vertices_m.len() == r.positions_m.len())
                .unwrap_or(false)
            {
                Some(pose.vertices_m.as_slice())
            } else {
                None
            }
        });
        let positions: Option<&[Vec3]> = if let Some(preview) = preview_positions.flatten() {
            Some(preview)
        } else if self.frames.is_empty() {
            result.map(|r| r.positions_m.as_slice())
        } else {
            let index = self.current_frame.min(self.frames.len() - 1);
            Some(self.frames[index].positions_m.as_slice())
        };
        let frame_index = if self.frames.is_empty() {
            None
        } else {
            Some(self.current_frame.min(self.frames.len() - 1))
        };
        let frame_body: Option<Vec<Vec3>> = frame_index
            .and_then(|index| self.frames[index].body_positions_m.clone())
            .or_else(|| {
                let result = result?;
                let mesh = result.avatar_mesh.as_ref()?;
                let time = frame_index
                    .map(|index| self.frames[index].simulated_time_s)
                    .unwrap_or(result.summary.simulated_time_s);
                mesh.posed_vertices_at(time).ok()
            });
        match (result, positions) {
            (Some(result), Some(positions)) if positions.len() == result.positions_m.len() => {
                let frame = ClothFrame {
                    positions,
                    body_positions: frame_body.as_deref(),
                    triangles: &result.triangles,
                    pieces: &result.pieces,
                    pattern_positions_mm: if result.pattern_positions_mm.len() == positions.len() {
                        Some(&result.pattern_positions_mm)
                    } else {
                        None
                    },
                    seam_lines: &result.seam_lines,
                    pinned_particles: &result.pinned_particles,
                    tacks: &result.tacks,
                    trims: &result.trims,
                    buttonholes: &result.buttonholes,
                    retopo: if self.show_retopo_overlay {
                        self.ai_generated.as_ref().map(|generated| RetopoOverlay {
                            positions_m: &generated.retopo.positions_m,
                            quads: &generated.retopo.quads,
                        })
                    } else {
                        None
                    },
                };
                renderer.render_rgba(Some(&frame), &settings)
            }
            _ => renderer.render_rgba(None, &settings),
        }
    }

    fn fit_camera_to_garment(&mut self, aspect: f32) {
        if let Some(result) = &self.result {
            if !result.positions_m.is_empty() {
                let mut min = [f32::INFINITY; 3];
                let mut max = [f32::NEG_INFINITY; 3];
                for p in &result.positions_m {
                    let v = [p.x as f32, p.y as f32, p.z as f32];
                    for axis in 0..3 {
                        min[axis] = min[axis].min(v[axis]);
                        max[axis] = max[axis].max(v[axis]);
                    }
                }
                self.camera.fit_to_bounds(min, max, aspect);
                self.fit_to_garment = false;
                self.viewport_dirty = true;
                self.status_message = "Camera fitted to garment.".to_owned();
                return;
            }
        }
        self.camera = Camera::default();
        self.fit_to_garment = false;
        self.viewport_dirty = true;
        self.status_message = "Camera reset.".to_owned();
    }

    fn focus_selected_piece(&mut self, aspect: f32) {
        let Some(result) = &self.result else {
            self.status_message = "Run a simulation before focusing a piece.".to_owned();
            return;
        };
        let Some(index) = self.selected_piece else {
            self.status_message = "Select a piece before focusing.".to_owned();
            return;
        };
        let Some(piece) = result.pieces.get(index) else {
            return;
        };
        let start = piece.particle_range[0].min(result.positions_m.len());
        let end = piece.particle_range[1].min(result.positions_m.len());
        if start >= end {
            return;
        }
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for p in &result.positions_m[start..end] {
            let v = [p.x as f32, p.y as f32, p.z as f32];
            for axis in 0..3 {
                min[axis] = min[axis].min(v[axis]);
                max[axis] = max[axis].max(v[axis]);
            }
        }
        let center = [
            (min[0] + max[0]) * 0.5,
            (min[1] + max[1]) * 0.5,
            (min[2] + max[2]) * 0.5,
        ];
        let radius =
            ((max[0] - min[0]).powi(2) + (max[1] - min[1]).powi(2) + (max[2] - min[2]).powi(2))
                .sqrt()
                * 0.5;
        self.camera.focus(center, radius, aspect);
        self.fit_to_garment = false;
        self.viewport_dirty = true;
        self.status_message = format!("Camera focused on piece '{}'.", piece.id);
    }

    /// Render a turntable sequence for the current result into `dir`.
    pub fn render_turntable_to_dir(
        &mut self,
        dir: &Path,
        frames: u32,
        prefix: &str,
        px: [u32; 2],
    ) -> Result<usize, String> {
        let Some(result) = self.result.as_ref() else {
            return Err("Run a simulation before rendering a turntable.".to_owned());
        };
        let renderer = match &self.viewport_renderer {
            Some(Ok(renderer)) => renderer,
            _ => {
                let created = ViewportRenderer::new()
                    .map_err(|err| format!("creating wgpu renderer: {err}"))?;
                self.viewport_adapter = created.adapter_description();
                self.viewport_renderer = Some(Ok(created));
                match self.viewport_renderer.as_ref() {
                    Some(Ok(renderer)) => renderer,
                    _ => return Err("wgpu renderer missing".to_owned()),
                }
            }
        };
        let settings = self.viewport_settings(px);
        let positions: Option<&[Vec3]> = if self.frames.is_empty() {
            None
        } else {
            let index = self.current_frame.min(self.frames.len() - 1);
            Some(self.frames[index].positions_m.as_slice())
        };
        let written =
            renderer.render_turntable_to_dir(result, positions, &settings, dir, frames, prefix)?;
        Ok(written.len())
    }

    fn uses_avatar(pattern: &Pattern) -> bool {
        let has_sleeves = pattern
            .pieces
            .iter()
            .any(|piece| piece.id.starts_with("sleeve"));
        let has_tshirt = pattern.pieces.iter().any(|piece| piece.id == "front")
            && pattern.pieces.iter().any(|piece| piece.id == "back")
            && has_sleeves;
        let has_layered = pattern
            .pieces
            .iter()
            .any(|piece| piece.id.ends_with("_front"))
            && pattern
                .pieces
                .iter()
                .any(|piece| piece.id.ends_with("_back"));
        has_tshirt || has_layered
    }

    fn sim_config_for(&self, pattern: &Pattern) -> SimConfig {
        let avatar = self.settings.force_avatar.unwrap_or_else(|| {
            Self::uses_avatar(pattern) || self.settings.imported_avatar.is_some()
        });
        let mut config = SimConfig {
            avatar,
            imported_avatar: self.settings.imported_avatar.clone(),
            steps: self
                .settings
                .steps
                .map(|s| s as usize)
                .unwrap_or(if avatar { 240 } else { 180 }),
            spacing_mm: self.settings.spacing_mm.unwrap_or(25.0),
            iterations: self
                .settings
                .iterations
                .map(|s| s as usize)
                .unwrap_or(if avatar { 12 } else { 8 }),
            body_size: self.settings.body_size,
            body_pose: self.settings.body_pose,
            self_collision: self.settings.self_collision,
            layer_gap_mm: self.settings.layer_gap_mm,
            avatar_measurements: self.settings.avatar_measurements,
            pose_blend: self.settings.pose_blend,
            piece_fabrics: self.settings.piece_fabrics.clone(),
            pressure_mode: self.settings.pressure_mode,
            solver: self.settings.solver,
            rig_animation: self.settings.rig_animation,
            layer_settings: self.settings.layer_settings.clone(),
            body_motion: self.settings.body_motion,
            body_motion_cycles: self.settings.body_motion_cycles,
            ..SimConfig::default()
        };
        if let Some(substeps) = self.settings.substeps {
            config.substeps = substeps as usize;
        }
        config.apply_fabric(self.settings.fabric);
        config.wind_speed_m_s = self.settings.wind_speed_m_s;
        config.wind_gust_m_s = self.settings.wind_gust_m_s;
        let wind_angle = (self.settings.wind_direction_deg.to_radians()) as f64;
        config.wind_direction = Vec3::new(wind_angle.sin(), 0.0, wind_angle.cos());
        config.pressure_pa = self.settings.pressure_pa;
        if self.settings.pressure_selected_only {
            if let Some(index) = self.selected_piece {
                if let Some(piece) = pattern.pieces.get(index) {
                    config.pressure_pieces = vec![piece.id.clone()];
                }
            }
        } else if !self.settings.pressure_piece_ids.is_empty() {
            config.pressure_pieces = self.settings.pressure_piece_ids.clone();
        }
        config
    }

    fn mark_config_changed(&mut self, message: String) {
        if self.result.is_some() {
            self.sim_stale = true;
        }
        self.viewport_dirty = true;
        self.status_message = message;
    }

    /// Generate a design draft from the prompt or sketch path and show it for review.
    /// Nothing is simulated until the user accepts.
    pub fn generate_design_draft(&mut self) {
        self.design_error = None;
        let sketch = self.design_sketch.trim().to_owned();
        let prompt = self.design_prompt.trim().to_owned();
        let result = if !sketch.is_empty() {
            match sketch_to_draft(Path::new(&sketch), &SketchOptions::default()) {
                Ok((draft, _trace)) => Ok(draft),
                Err(err) => Err(err.to_string()),
            }
        } else if prompt.is_empty() {
            Err("Enter a prompt or a sketch path first.".to_owned())
        } else {
            DesignDraft::from_prompt(&prompt).map_err(|err| err.to_string())
        };
        match result {
            Ok(draft) => {
                self.design_previous = Some(self.pattern.clone());
                self.pattern = draft.pattern.clone();
                self.pattern_path = None;
                self.design_draft = Some(draft);
                self.result = None;
                self.frames.clear();
                self.current_frame = 0;
                self.sim_status = SimStatus::Idle;
                self.sim_stale = false;
                self.sim_error = None;
                self.selected_piece = Some(0);
                self.selected_sewing = None;
                self.selected_vertex = None;
                self.view.initialized = false;
                self.viewport_dirty = true;
                self.status_message =
                    "Design draft ready. Review it, accept, edit, or discard before simulating."
                        .to_owned();
            }
            Err(err) => {
                self.design_error = Some(err);
            }
        }
    }

    fn accept_design_and_simulate(&mut self) {
        if self.design_draft.take().is_some() {
            self.design_previous = None;
            self.history.push(self.pattern.clone());
            self.history_index = self.history.len() - 1;
            self.status_message =
                "Design accepted. Simulating on the avatar with the fabric from the design."
                    .to_owned();
            let fabric = if self.design_sketch.trim().is_empty() {
                muslin_core::parse_prompt(&self.design_prompt)
                    .ok()
                    .map(|(spec, _)| spec.fabric)
            } else {
                None
            };
            if let Some(fabric) = fabric {
                self.settings.fabric = fabric;
            }
            self.start_simulation();
        }
    }

    fn commit_design_draft(&mut self) {
        if self.design_draft.take().is_some() {
            self.design_previous = None;
            self.history.push(self.pattern.clone());
            self.history_index = self.history.len() - 1;
            self.status_message =
                "Draft committed for editing. Move points or edit pieces, then press Simulate."
                    .to_owned();
        }
    }

    fn discard_design_draft(&mut self) {
        if let Some(previous) = self.design_previous.take() {
            self.pattern = previous;
            self.view.initialized = false;
            self.viewport_dirty = true;
            self.selected_piece = Some(0);
            self.selected_sewing = None;
            self.selected_vertex = None;
            self.sim_status = SimStatus::Idle;
            self.sim_stale = false;
            self.status_message = "Design draft discarded.".to_owned();
        }
        self.design_draft = None;
        self.design_error = None;
    }

    fn design_panel(&mut self, ui: &mut Ui) {
        section_label(ui, "Design assistant");
        ui.label(
            RichText::new("Offline, deterministic rule-based generator. No network, no API keys.")
                .size(TEXT_CAPTION)
                .color(faint()),
        );
        ui.add_space(4.0);
        ui.label(RichText::new("Prompt").size(TEXT_CAPTION).color(muted()));
        ui.add(
            egui::TextEdit::singleline(&mut self.design_prompt)
                .hint_text("pleated midi skirt in denim")
                .desired_width(inspector_width() - 68.0),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new("Sketch path (.svg / .png), optional")
                .size(TEXT_CAPTION)
                .color(muted()),
        );
        ui.add(
            egui::TextEdit::singleline(&mut self.design_sketch)
                .hint_text("examples/sketch-dress.png")
                .desired_width(inspector_width() - 68.0),
        );
        ui.add_space(4.0);
        if action_button(ui, "sparkles", "Generate draft", true, true).clicked() {
            self.generate_design_draft();
        }
        if let Some(err) = &self.design_error {
            ui.label(RichText::new(err).size(TEXT_CAPTION).color(danger()));
        }
        if let Some(draft) = self.design_draft.clone() {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                pill(ui, "DRAFT", warning());
                ui.label(
                    RichText::new("Not simulated until you accept")
                        .size(TEXT_CAPTION)
                        .color(faint()),
                );
            });
            ui.label(
                RichText::new(&draft.understanding.summary)
                    .size(TEXT_CAPTION)
                    .color(text()),
            );
            ui.add_space(3.0);
            for field in draft.understanding.fields.iter().take(10) {
                ui.label(
                    RichText::new(format!(
                        "{}: {} ({})",
                        field.field, field.value, field.source
                    ))
                    .size(TEXT_CAPTION)
                    .color(muted()),
                );
            }
            ui.add_space(3.0);
            ui.label(
                RichText::new(format!(
                    "{} pieces, {} proposed seams, {} length mismatch(es), {} pleat(s)",
                    draft.pattern.pieces.len(),
                    draft.sewing_plan.pairs.len(),
                    draft.sewing_plan.mismatches.len(),
                    draft.pattern.pleats.len()
                ))
                .size(TEXT_CAPTION)
                .color(text()),
            );
            for pair in draft.sewing_plan.pairs.iter().take(8) {
                ui.label(
                    RichText::new(format!(
                        "{}.{} <-> {}.{} (diff {:+.1}%)",
                        pair.a.piece,
                        pair.a.seam,
                        pair.b.piece,
                        pair.b.seam,
                        pair.length_diff_percent
                    ))
                    .size(TEXT_CAPTION)
                    .color(muted()),
                );
            }
            for mismatch in &draft.sewing_plan.mismatches {
                ui.label(
                    RichText::new(format!(
                        "Mismatch {}.{} <-> {}.{}: {:+.1}%",
                        mismatch.a.piece,
                        mismatch.a.seam,
                        mismatch.b.piece,
                        mismatch.b.seam,
                        mismatch.length_diff_percent
                    ))
                    .size(TEXT_CAPTION)
                    .color(danger()),
                );
            }
            ui.add_space(5.0);
            ui.horizontal_wrapped(|ui| {
                if action_button(ui, "check", "Accept and simulate", true, true).clicked() {
                    self.accept_design_and_simulate();
                }
                if action_button(ui, "pen-line", "Edit first", false, true).clicked() {
                    self.commit_design_draft();
                }
                if action_button(ui, "x", "Discard", false, true).clicked() {
                    self.discard_design_draft();
                }
            });
        }
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(8.0);
    }

    fn sync_layer_settings(&mut self) {
        let mut layers: Vec<i32> = self
            .pattern
            .pieces
            .iter()
            .map(|piece| piece.layer)
            .collect();
        layers.sort_unstable();
        layers.dedup();
        let fallback = self.settings.fabric;
        self.settings
            .layer_settings
            .retain(|setting| layers.contains(&setting.layer));
        for layer in layers {
            if !self
                .settings
                .layer_settings
                .iter()
                .any(|setting| setting.layer == layer)
            {
                self.settings.layer_settings.push(LayerSetting {
                    layer,
                    fabric: Some(fallback),
                    pressure_scale: 1.0,
                });
            }
        }
        self.settings
            .layer_settings
            .sort_by_key(|setting| setting.layer);
    }

    fn start_simulation(&mut self) {
        self.sync_layer_settings();
        if let Some(cancel) = self.sim_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.rig_source = None;
        self.rig_form.sync_joint = None;
        self.sim_generation = self.sim_generation.wrapping_add(1);
        let generation = self.sim_generation;
        let pattern = self.pattern.clone();
        let config = self.sim_config_for(&pattern);
        self.frames.clear();
        self.result = None;
        self.current_frame = 0;
        self.playing = false;
        self.sim_stale = false;
        self.sim_error = None;
        self.sim_status = SimStatus::Running;
        self.viewport_dirty = true;
        self.status_message = if config.avatar {
            "Simulating the T-shirt on the avatar in a worker thread.".to_owned()
        } else {
            "Running cloth simulation in a worker thread.".to_owned()
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        std::thread::spawn(move || {
            let result = simulate_with_frames(&pattern, &config, 30, |frame| {
                if !worker_cancel.load(Ordering::Relaxed) {
                    let _ = tx.send(SimMessage::Frame {
                        generation,
                        frame: frame.clone(),
                    });
                }
            });
            if worker_cancel.load(Ordering::Relaxed) {
                return;
            }
            match result {
                Ok(result) => {
                    let _ = tx.send(SimMessage::Done {
                        generation,
                        result: Box::new(result),
                    });
                }
                Err(err) => {
                    let _ = tx.send(SimMessage::Error {
                        generation,
                        message: err.to_string(),
                    });
                }
            }
        });
        self.sim_rx = Some(rx);
        self.sim_cancel = Some(cancel);
    }

    fn start_auto_fit(&mut self) {
        if let Some(cancel) = self.sim_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.sim_generation = self.sim_generation.wrapping_add(1);
        let generation = self.sim_generation;
        let pattern = self.pattern.clone();
        let config = self.sim_config_for(&pattern);
        let options = AutoFitOptions {
            max_iterations: 2,
            sim: config,
        };
        self.sim_stale = false;
        self.sim_error = None;
        self.sim_status = SimStatus::Running;
        self.viewport_dirty = true;
        self.status_message =
            "Auto-fit: simulating the baseline and up to 2 easier/longer candidates.".to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        std::thread::spawn(move || {
            if worker_cancel.load(Ordering::Relaxed) {
                return;
            }
            match auto_fit_pattern(&pattern, &options) {
                Ok(outcome) => {
                    let _ = tx.send(SimMessage::FitDone {
                        generation,
                        outcome: Box::new(outcome),
                    });
                }
                Err(err) => {
                    let _ = tx.send(SimMessage::Error {
                        generation,
                        message: err.to_string(),
                    });
                }
            }
        });
        self.sim_rx = Some(rx);
        self.sim_cancel = Some(cancel);
    }

    fn poll_simulation(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.sim_rx else {
            return;
        };
        let mut messages = Vec::new();
        loop {
            match rx.try_recv() {
                Ok(message) => messages.push(message),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        let mut clear_rx = false;
        for message in messages {
            match message {
                SimMessage::Frame { generation, frame } => {
                    if generation != self.sim_generation {
                        continue;
                    }
                    let follow = self.current_frame + 2 >= self.frames.len();
                    if self.frames.last().map(|f| f.step) == Some(frame.step) {
                        if let Some(last) = self.frames.last_mut() {
                            *last = frame;
                        }
                    } else {
                        self.frames.push(frame);
                    }
                    if follow && !self.playing {
                        self.current_frame = self.frames.len() - 1;
                    }
                    self.viewport_dirty = true;
                }
                SimMessage::Done { generation, result } => {
                    if generation != self.sim_generation {
                        continue;
                    }
                    if self.frames.is_empty()
                        || self.frames.last().map(|f| f.positions_m.len())
                            != Some(result.positions_m.len())
                    {
                        self.frames.push(SimulationFrame {
                            step: result.summary.step_count,
                            simulated_time_s: result.summary.simulated_time_s,
                            positions_m: result.positions_m.clone(),
                            body_positions_m: result.avatar_mesh.as_ref().and_then(|mesh| {
                                mesh.posed_vertices_at(result.summary.simulated_time_s).ok()
                            }),
                        });
                    } else if let Some(last) = self.frames.last_mut() {
                        if last.step != result.summary.step_count {
                            self.frames.push(SimulationFrame {
                                step: result.summary.step_count,
                                simulated_time_s: result.summary.simulated_time_s,
                                positions_m: result.positions_m.clone(),
                                body_positions_m: result.avatar_mesh.as_ref().and_then(|mesh| {
                                    mesh.posed_vertices_at(result.summary.simulated_time_s).ok()
                                }),
                            });
                        }
                    }
                    self.current_frame = self.frames.len().saturating_sub(1);
                    self.sim_status = SimStatus::Done;
                    self.sim_stale = false;
                    self.sim_error = None;
                    self.status_message = format!(
                        "Simulation complete: {} particles, stitch gap {:.2} mm, mean stretch {:.2}%.",
                        result.summary.particle_count,
                        result.summary.stitch_gap_max_mm,
                        result.summary.stretch_error_mean_ratio * 100.0
                    );
                    let result = *result;
                    self.fit_metrics = Some(critique(&self.pattern, &result, &result.config));
                    self.result = Some(result);
                    self.viewport_dirty = true;
                    clear_rx = true;
                }
                SimMessage::FitDone {
                    generation,
                    outcome,
                } => {
                    if generation != self.sim_generation {
                        continue;
                    }
                    let outcome = *outcome;
                    self.pattern = outcome.pattern;
                    self.push_history();
                    self.dirty = true;
                    self.validation_issue = None;
                    self.refresh_validation();
                    let result = outcome.result;
                    self.frames.clear();
                    self.frames.push(SimulationFrame {
                        step: result.summary.step_count,
                        simulated_time_s: result.summary.simulated_time_s,
                        positions_m: result.positions_m.clone(),
                        body_positions_m: result.avatar_mesh.as_ref().and_then(|mesh| {
                            mesh.posed_vertices_at(result.summary.simulated_time_s).ok()
                        }),
                    });
                    self.current_frame = 0;
                    self.sim_status = SimStatus::Done;
                    self.sim_stale = false;
                    self.sim_error = None;
                    self.fit_metrics = Some(critique(&self.pattern, &result, &result.config));
                    self.status_message = format!(
                        "Auto-fit kept iteration {}: fit score {:.1}/100 ({}).",
                        outcome.fit_report.best_iteration,
                        outcome.fit_report.best_fit_score,
                        if outcome.fit_report.best_fit_ok {
                            "within target"
                        } else {
                            "best available"
                        }
                    );
                    self.result = Some(result);
                    self.viewport_dirty = true;
                    clear_rx = true;
                }
                SimMessage::Error {
                    generation,
                    message,
                } => {
                    if generation != self.sim_generation {
                        continue;
                    }
                    self.sim_status = SimStatus::Error;
                    self.sim_error = Some(message.clone());
                    self.status_message = format!("Simulation failed: {message}");
                    clear_rx = true;
                    self.viewport_dirty = true;
                }
            }
        }
        if clear_rx {
            self.sim_rx = None;
            self.sim_cancel = None;
        }
        let _ = ctx;
    }

    fn tick_playback(&mut self, ctx: &egui::Context) {
        if !self.playing {
            return;
        }
        if let Some(clip) = self.selected_motion_clip() {
            if clip.times_s.len() < 2 {
                return;
            }
            let duration = (clip.times_s.last().copied().unwrap_or(0.0)
                - clip.times_s.first().copied().unwrap_or(0.0))
            .max(1e-6);
            let dt = ctx.input(|i| i.stable_dt).min(0.1) as f64;
            self.motion_time_s += dt * self.playback_speed as f64;
            if self.motion_time_s >= duration {
                if self.loop_playback {
                    self.motion_time_s = 0.0;
                } else {
                    self.motion_time_s = duration;
                    self.playing = false;
                }
            }
            self.viewport_dirty = true;
            ctx.request_repaint_after(Duration::from_millis(30));
            return;
        }
        if self.frames.len() < 2 {
            return;
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        self.play_accum += dt;
        let interval = 1.0 / (12.0 * self.playback_speed.max(0.25));
        while self.play_accum >= interval {
            self.play_accum -= interval;
            if self.current_frame + 1 < self.frames.len() {
                self.current_frame += 1;
            } else if self.loop_playback {
                self.current_frame = 0;
            } else {
                self.playing = false;
                break;
            }
            self.viewport_dirty = true;
        }
    }

    fn sim_running(&self) -> bool {
        self.sim_status == SimStatus::Running
    }

    fn push_history(&mut self) {
        if self.history_index + 1 < self.history.len() {
            self.history.truncate(self.history_index + 1);
        }
        if self.history.get(self.history_index) != Some(&self.pattern) {
            self.history.push(self.pattern.clone());
            self.history_index = self.history.len() - 1;
            if self.history.len() > 80 {
                self.history.remove(0);
                self.history_index = self.history_index.saturating_sub(1);
            }
        }
    }

    fn on_pattern_edited(&mut self, message: &str) {
        self.push_history();
        if self.result.is_some() {
            self.sim_stale = true;
        }
        self.dirty = true;
        self.validation_issue = None;
        self.grade_source = None;
        self.refresh_validation();
        self.status_message = message.to_owned();
        self.viewport_dirty = true;
    }

    /// Apply a dart or pleat edit and refresh the 3D drape live when a result already exists.
    fn on_pattern_edited_live(&mut self, message: &str) {
        self.on_pattern_edited(message);
        if !self.headless && self.result.is_some() {
            self.start_simulation();
            self.status_message = format!("{message} - updating 3D view");
        }
    }

    fn apply_grade_nest(
        &mut self,
        base: GradeSize,
        sizes: &[GradeSize],
        spacing_mm: f64,
    ) -> Result<String, String> {
        let source = self
            .grade_source
            .clone()
            .unwrap_or_else(|| self.pattern.clone());
        let nest = grade_nest(&source, base, sizes, spacing_mm).map_err(|err| err.to_string())?;
        self.pattern = nest;
        self.selected_piece = Some(0);
        self.selected_sewing = None;
        self.selected_vertex = None;
        self.view.initialized = false;
        let message = format!(
            "Graded nest: {} sizes, {} pieces (base {})",
            sizes.len(),
            self.pattern.pieces.len(),
            base.label()
        );
        self.on_pattern_edited(&message);
        self.grade_source = Some(source);
        self.grade_status = message.clone();
        Ok(message)
    }

    fn apply_grade_to_size(
        &mut self,
        base: GradeSize,
        target: GradeSize,
    ) -> Result<String, String> {
        let source = self
            .grade_source
            .clone()
            .unwrap_or_else(|| self.pattern.clone());
        let graded = grade_pattern(&source, base, target).map_err(|err| err.to_string())?;
        self.pattern = graded;
        self.selected_piece = Some(0);
        self.selected_sewing = None;
        self.selected_vertex = None;
        self.view.initialized = false;
        let message = format!(
            "Graded pattern from {} to {} ({} pieces)",
            base.label(),
            target.label(),
            self.pattern.pieces.len()
        );
        self.on_pattern_edited(&message);
        self.grade_source = Some(source);
        self.grade_status = message.clone();
        Ok(message)
    }

    fn export_graded_sizes(&mut self, base: GradeSize) -> Result<String, String> {
        let source = self
            .grade_source
            .clone()
            .unwrap_or_else(|| self.pattern.clone());
        let raw = self.grade_export_path.trim();
        let prefix = if raw.is_empty() { "graded" } else { raw };
        let path = PathBuf::from(prefix);
        let parent = path.parent().unwrap_or_else(|| Path::new(""));
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|stem| !stem.trim().is_empty())
            .unwrap_or("pattern");
        let mut written = Vec::new();
        for size in GradeSize::ALL {
            let graded = grade_pattern(&source, base, size).map_err(|err| err.to_string())?;
            for extension in ["svg", "dxf"] {
                let target = parent.join(format!("{stem}-{}.{extension}", size.label()));
                write_pattern_file(&target, &graded).map_err(|err| err.to_string())?;
                written.push(target.display().to_string());
            }
        }
        let message = format!(
            "Exported {} graded files ({} sizes, SVG and DXF) from base {}: {}",
            written.len(),
            GradeSize::ALL.len(),
            base.label(),
            if written.len() > 2 {
                format!("{} ... {}", written[0], written[written.len() - 1])
            } else {
                written.join(", ")
            }
        );
        self.grade_status = message.clone();
        self.status_message = message.clone();
        Ok(message)
    }

    fn add_default_dart_at_selected(&mut self) -> Result<String, String> {
        let Some(index) = self.selected_piece else {
            return Err("Select a piece to place a dart.".to_owned());
        };
        let Some(piece) = self.pattern.pieces.get(index) else {
            return Err("Select a piece to place a dart.".to_owned());
        };
        let piece_id = piece.id.clone();
        let centre = polygon_centroid(&sample_path(&piece.outline, 8));
        let mut suffix = piece.internal_lines.len() + 1;
        let line_id = loop {
            let candidate = format!("dart-{suffix}");
            if !piece.internal_lines.iter().any(|line| line.id == candidate) {
                break candidate;
            }
            suffix += 1;
        };
        let apex = PVec2::new(centre.x, centre.y - 45.0);
        let leg_a = PVec2::new(centre.x - 14.0, centre.y + 45.0);
        let leg_b = PVec2::new(centre.x + 14.0, centre.y + 45.0);
        let before = self.pattern.clone();
        if let Err(err) = add_dart(
            &mut self.pattern,
            &piece_id,
            &line_id,
            "Placed dart",
            apex,
            leg_a,
            leg_b,
        ) {
            self.pattern = before;
            return Err(err.to_string());
        }
        let message = format!("Placed dart '{line_id}' on '{piece_id}'");
        self.on_pattern_edited_live(&message);
        Ok(message)
    }

    fn load_motion_clip_from_path(&mut self) -> Result<String, String> {
        let path = PathBuf::from(self.motion_path.trim());
        let clip = import_motion_file(&path, None).map_err(|err| {
            self.motion_error = Some(err.to_string());
            self.motion_status = format!("Import failed: {err}");
            err.to_string()
        })?;
        let message = format!(
            "{}: {} · {} joints · {} frames · {:.0} fps · {:.2} s",
            clip.name,
            clip.source_format,
            clip.source_joint_count,
            clip.source_frame_count,
            clip.fps,
            clip.duration_s
        );
        self.motion_clip_name = format!("{}_{}", clip.name, clip.source_format);
        self.motion_error = None;
        self.motion_status = format!("Imported motion clip {message}");
        self.motion_clip = Some(clip);
        Ok(self.motion_status.clone())
    }

    fn motion_retime(&self) -> MotionRetime {
        MotionRetime {
            speed: self.motion_speed,
            start_s: self.motion_start_s,
            duration_s: if self.motion_use_duration {
                Some(self.motion_duration_s)
            } else {
                None
            },
            sample_fps: self.motion_sample_fps,
        }
    }

    fn apply_loaded_motion_to_rig(&mut self) -> Result<String, String> {
        let Some(clip) = self.motion_clip.clone() else {
            return Err("Import a BVH or FBX motion file first.".to_owned());
        };
        let retime = self.motion_retime();
        let Some(result) = self.result.as_mut() else {
            return Err("Run a simulation first to create a rig.".to_owned());
        };
        if result.rig.is_none() {
            if result.frames.len() < 2 {
                return Err(
                    "Run a simulation with Rig animation enabled to create a rig.".to_owned(),
                );
            }
            result.rig = Some(generate_rig(result));
        }
        let name = if self.motion_clip_name.trim().is_empty() {
            clip.name.clone()
        } else {
            self.motion_clip_name.trim().to_owned()
        };
        let rig = result.rig.as_mut().expect("rig ensured");
        let rig_clip = retarget_motion_to_rig(rig, &clip, &retime, Some(&name))
            .map_err(|err| err.to_string())?;
        let duration = rig_clip.times_s.last().copied().unwrap_or(0.0);
        let message = format!(
            "Applied '{}' to rig clip '{}' ({} tracks, {:.2} s, {} keys, {:.1}x speed, {:.0} fps)",
            clip.name,
            rig_clip.name,
            rig_clip.tracks.len(),
            duration,
            rig_clip.times_s.len(),
            retime.speed,
            retime.sample_fps
        );
        self.motion_selected_rig_clip = rig_clip.name.clone();
        self.motion_blend_b = rig_clip.name.clone();
        self.motion_time_s = 0.0;
        self.motion_error = None;
        self.motion_status = message.clone();
        self.status_message = message.clone();
        Ok(message)
    }

    fn blend_rig_clips_now(&mut self) -> Result<String, String> {
        let Some(result) = self.result.as_mut() else {
            return Err("Run a simulation first to create rig clips.".to_owned());
        };
        let Some(rig) = result.rig.as_mut() else {
            return Err("Run a simulation with Rig animation enabled first.".to_owned());
        };
        let clip_a = rig
            .clips
            .iter()
            .find(|clip| clip.name == self.motion_blend_a)
            .cloned()
            .ok_or_else(|| format!("rig clip '{}' not found", self.motion_blend_a))?;
        let clip_b = rig
            .clips
            .iter()
            .find(|clip| clip.name == self.motion_blend_b)
            .cloned()
            .ok_or_else(|| format!("rig clip '{}' not found", self.motion_blend_b))?;
        let name = if self.motion_blend_name.trim().is_empty() {
            "blend".to_owned()
        } else {
            self.motion_blend_name.trim().to_owned()
        };
        let blended = blend_rig_clips(&clip_a, &clip_b, self.motion_blend_weight, &name)
            .map_err(|err| err.to_string())?;
        if let Some(existing) = rig.clips.iter_mut().find(|clip| clip.name == name) {
            *existing = blended.clone();
        } else {
            rig.clips.push(blended.clone());
        }
        let duration = blended.times_s.last().copied().unwrap_or(0.0);
        let message = format!(
            "Blended '{}' and '{}' into '{}' (weight {:.2}, {:.2} s, {} tracks)",
            clip_a.name,
            clip_b.name,
            blended.name,
            self.motion_blend_weight,
            duration,
            blended.tracks.len()
        );
        self.motion_selected_rig_clip = blended.name.clone();
        self.motion_time_s = 0.0;
        self.motion_error = None;
        self.motion_status = message.clone();
        self.status_message = message.clone();
        Ok(message)
    }

    fn selected_motion_clip(&self) -> Option<RigClip> {
        if self.motion_selected_rig_clip.is_empty() {
            return None;
        }
        self.result
            .as_ref()
            .and_then(|result| result.rig.as_ref())
            .and_then(|rig| {
                rig.clips
                    .iter()
                    .find(|clip| clip.name == self.motion_selected_rig_clip)
            })
            .cloned()
    }

    fn refresh_validation(&mut self) {
        self.validation_issues = validation_issues(&self.pattern);
    }

    fn refresh_library(&mut self) {
        match list_library(&self.library_dir) {
            Ok(entries) => {
                self.library_entries = entries;
                self.library_error = None;
            }
            Err(err) => {
                self.library_entries.clear();
                self.library_error = Some(err.to_string());
            }
        }
    }

    fn snap_world(&self, point: PVec2) -> PVec2 {
        if !self.snap_enabled || self.snap_mm <= 0.0 {
            return point;
        }
        PVec2::new(
            (point.x / self.snap_mm).round() * self.snap_mm,
            (point.y / self.snap_mm).round() * self.snap_mm,
        )
    }

    fn reject_edit(
        &mut self,
        message: String,
        piece_id: Option<String>,
        segment_id: Option<String>,
    ) {
        self.validation_issue = Some(ValidationIssue {
            message: message.clone(),
            piece_id,
            segment_id,
        });
        self.status_message = message;
    }

    fn delete_selected_piece(&mut self) {
        let Some(index) = self.selected_piece else {
            self.status_message = "Select a piece to delete.".to_owned();
            return;
        };
        let Some(piece) = self.pattern.pieces.get(index) else {
            return;
        };
        let piece_id = piece.id.clone();
        let before = self.pattern.clone();
        match remove_piece(&mut self.pattern, &piece_id) {
            Ok(()) => {
                self.selected_piece = Some(index.min(self.pattern.pieces.len().saturating_sub(1)));
                self.selected_vertex = None;
                self.selected_sewing = None;
                self.on_pattern_edited(&format!("Deleted piece '{piece_id}'"));
            }
            Err(err) => {
                self.pattern = before;
                self.reject_edit(
                    format!("Could not delete piece '{piece_id}': {err}"),
                    Some(piece_id),
                    None,
                );
            }
        }
    }

    fn remove_selected_sewing(&mut self) {
        let Some(index) = self.selected_sewing else {
            return;
        };
        let Some(relation) = self.pattern.sewing.get(index) else {
            return;
        };
        let id = relation.id.clone();
        let before = self.pattern.clone();
        match remove_sewing(&mut self.pattern, &id) {
            Ok(()) => {
                self.selected_sewing = None;
                self.on_pattern_edited(&format!("Removed sewing '{id}'"));
            }
            Err(err) => {
                self.pattern = before;
                self.status_message = format!("Could not remove sewing: {err}");
            }
        }
    }

    fn change_sewing_stage(&mut self, index: usize, stage: u32) {
        let Some(relation) = self.pattern.sewing.get(index) else {
            return;
        };
        let id = relation.id.clone();
        let before = self.pattern.clone();
        match set_sewing_stage(&mut self.pattern, &id, stage) {
            Ok(()) => self.on_pattern_edited(&format!("Set sewing '{id}' to stage {stage}")),
            Err(err) => {
                self.pattern = before;
                self.status_message = format!("Could not set sewing stage: {err}");
            }
        }
    }

    fn rename_selected_piece(&mut self) {
        let Some(index) = self.selected_piece else {
            return;
        };
        let Some(piece) = self.pattern.pieces.get(index) else {
            return;
        };
        let piece_id = piece.id.clone();
        let name = self.piece_name_edit.trim().to_owned();
        let before = self.pattern.clone();
        match rename_piece(&mut self.pattern, &piece_id, &name) {
            Ok(()) => self.on_pattern_edited(&format!("Renamed piece '{piece_id}' to '{name}'")),
            Err(err) => {
                self.pattern = before;
                self.reject_edit(
                    format!("Could not rename piece: {err}"),
                    Some(piece_id),
                    None,
                );
            }
        }
    }

    fn set_selected_piece_layer(&mut self, layer: i32) {
        let Some(index) = self.selected_piece else {
            return;
        };
        let Some(piece) = self.pattern.pieces.get(index) else {
            return;
        };
        let piece_id = piece.id.clone();
        let before = self.pattern.clone();
        match set_piece_layer(&mut self.pattern, &piece_id, layer) {
            Ok(()) => self.on_pattern_edited(&format!("Set piece '{piece_id}' to layer {layer}")),
            Err(err) => {
                self.pattern = before;
                self.reject_edit(format!("Could not set layer: {err}"), Some(piece_id), None);
            }
        }
    }

    fn apply_segment_kind(&mut self, kind: SegmentKind) {
        let Some(vertex) = self.selected_vertex.clone() else {
            return;
        };
        let Some(segment_id) = vertex.segment.clone() else {
            return;
        };
        let Some(piece) = self.pattern.pieces.get(vertex.piece) else {
            return;
        };
        let piece_id = piece.id.clone();
        let before = self.pattern.clone();
        match set_segment_kind(&mut self.pattern, &piece_id, &segment_id, kind) {
            Ok(()) => self.on_pattern_edited(&format!(
                "Set segment '{segment_id}' on '{piece_id}' to {kind:?}"
            )),
            Err(err) => {
                self.pattern = before;
                self.reject_edit(
                    format!("Could not change segment: {err}"),
                    Some(piece_id),
                    Some(segment_id),
                );
            }
        }
    }

    fn remove_internal_line_from_selected(&mut self, line_id: &str) {
        let Some(index) = self.selected_piece else {
            return;
        };
        let Some(piece) = self.pattern.pieces.get(index) else {
            return;
        };
        let piece_id = piece.id.clone();
        let before = self.pattern.clone();
        match remove_internal_line(&mut self.pattern, &piece_id, line_id) {
            Ok(()) => self.on_pattern_edited(&format!(
                "Removed internal line '{line_id}' from '{piece_id}'"
            )),
            Err(err) => {
                self.pattern = before;
                self.reject_edit(
                    format!("Could not remove internal line: {err}"),
                    Some(piece_id),
                    None,
                );
            }
        }
    }

    fn run_pending_action(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending_action.take() else {
            return;
        };
        self.modal = None;
        match action {
            PendingAction::New(kind) => {
                let pattern = create_pattern(kind, None);
                self.pattern_path = None;
                self.replace_pattern(pattern, !self.headless);
                self.view.initialized = false;
            }
            PendingAction::Open(path) => self.open_path(&path),
            PendingAction::Quit => {
                self.dirty = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn undo(&mut self) {
        if self.history_index > 0 {
            self.history_index -= 1;
            self.pattern = self.history[self.history_index].clone();
            self.sim_stale = self.result.is_some();
            self.dirty = true;
            self.validation_issue = None;
            self.refresh_validation();
            self.selected_vertex = None;
            self.selected_sewing = None;
            self.selected_piece = self
                .selected_piece
                .map(|i| i.min(self.pattern.pieces.len().saturating_sub(1)));
            self.sel_drag = None;
            self.drag3d = None;
            self.retain_valid_selection();
            self.status_message = "Undo".to_owned();
            self.viewport_dirty = true;
        }
    }

    fn redo(&mut self) {
        if self.history_index + 1 < self.history.len() {
            self.history_index += 1;
            self.pattern = self.history[self.history_index].clone();
            self.sim_stale = self.result.is_some();
            self.dirty = true;
            self.validation_issue = None;
            self.refresh_validation();
            self.selected_vertex = None;
            self.selected_sewing = None;
            self.selected_piece = self
                .selected_piece
                .map(|i| i.min(self.pattern.pieces.len().saturating_sub(1)));
            self.sel_drag = None;
            self.drag3d = None;
            self.retain_valid_selection();
            self.status_message = "Redo".to_owned();
            self.viewport_dirty = true;
        }
    }

    fn replace_pattern(&mut self, pattern: Pattern, start_sim: bool) {
        self.pattern = pattern;
        self.history = vec![self.pattern.clone()];
        self.history_index = 0;
        self.selection.clear();
        self.sel_drag = None;
        self.drag3d = None;
        self.selected_piece = Some(0);
        self.selected_vertex = None;
        self.selected_sewing = None;
        self.frames.clear();
        self.result = None;
        self.sim_status = SimStatus::Idle;
        self.sim_stale = false;
        self.sim_error = None;
        self.playing = false;
        self.view.initialized = false;
        self.viewport_dirty = true;
        self.dirty = false;
        self.validation_issue = None;
        self.fit_metrics = None;
        self.refresh_validation();
        if let Some(cancel) = self.sim_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.sim_rx = None;
        if start_sim {
            self.start_simulation();
        }
    }

    /// Run settings and body/avatar currently in effect, for a stable run link.
    fn current_run_link_run(&self, pattern: &Pattern) -> RunLinkRun {
        let config = self.sim_config_for(pattern);
        RunLinkRun {
            steps: config.steps as u32,
            fabric: self.settings.fabric,
            spacing_mm: config.spacing_mm,
            substeps: config.substeps as u32,
            iterations: config.iterations as u32,
            wind_speed_m_s: config.wind_speed_m_s,
            avatar: config.avatar,
            self_collision: config.self_collision,
            body_size: config.body_size,
            body_pose: config.body_pose,
            avatar_measurements: config.avatar_measurements,
            pose_blend: config.pose_blend,
            imported_avatar: config.imported_avatar,
        }
    }

    /// Builds a `#run=v3p.` link for the current pattern, run settings, body and avatar.
    pub fn encode_current_run_link(&self) -> Result<String, String> {
        let run = self.current_run_link_run(&self.pattern);
        encode_run_link(&self.pattern, &run)
    }

    /// Opens a desktop run link: replaces the pattern and restores the run settings,
    /// body and avatar it was made with. A bad link leaves the app unchanged.
    pub fn open_run_link(&mut self, input: &str) -> Result<String, String> {
        let resolved = if muslin_core::parse_short_link_url(input.trim()).is_some() {
            crate::share_links::resolve_short_link(input)
                .map_err(|err| format!("Short link not opened: {err}."))?
        } else {
            input.trim().to_owned()
        };
        let data = decode_run_link(&resolved)?;
        let run = data.run.clone();
        let can_sim = !self.headless && validation_issues(&data.pattern).is_empty();
        self.pattern_path = None;
        self.settings.steps = Some(run.steps);
        self.settings.spacing_mm = Some(run.spacing_mm);
        self.settings.substeps = Some(run.substeps);
        self.settings.iterations = Some(run.iterations);
        self.settings.fabric = run.fabric;
        self.settings.wind_speed_m_s = run.wind_speed_m_s;
        self.settings.self_collision = run.self_collision;
        self.settings.body_size = run.body_size;
        self.settings.body_pose = run.body_pose;
        self.settings.avatar_measurements = run.avatar_measurements;
        self.settings.pose_blend = run.pose_blend;
        self.settings.imported_avatar = run.imported_avatar.clone();
        self.settings.force_avatar = Some(run.avatar);
        if run.imported_avatar.is_some() || run.avatar {
            self.show_avatar = true;
        }
        self.replace_pattern(data.pattern, can_sim);
        self.modal = None;
        self.run_link_error = None;
        let summary = format!(
            "Opened run link ({} characters): {} pieces, body {} {} pose, {}, run {} steps, {} fabric, spacing {} mm, {} substeps, {} iterations, wind {} m/s, avatar {}, self-collision {}",
            data.link_length,
            self.pattern.pieces.len(),
            run.body_size,
            run.body_pose,
            if run.avatar_measurements.is_some() {
                "custom measurements"
            } else {
                "preset measurements"
            },
            run.steps,
            run.fabric.as_str(),
            run.spacing_mm,
            run.substeps,
            run.iterations,
            run.wind_speed_m_s,
            if run.avatar { "on" } else { "off" },
            if run.self_collision { "on" } else { "off" }
        );
        self.status_message = summary.clone();
        Ok(summary)
    }

    fn open_path(&mut self, path: &str) {
        let path_buf = PathBuf::from(path.trim());
        if path.trim().is_empty() {
            self.status_message = "Enter a pattern path to open.".to_owned();
            return;
        }
        match Pattern::load_lenient(&path_buf) {
            Ok(pattern) => {
                self.pattern_path = Some(path_buf.clone());
                let can_sim = !self.headless && validation_issues(&pattern).is_empty();
                self.replace_pattern(pattern, can_sim);
                self.modal = None;
                self.pending_action = None;
                if self.validation_issues.is_empty() {
                    self.status_message = format!("Opened {}", path_buf.display());
                } else {
                    self.status_message = format!(
                        "Opened {} with {} validation issue(s); fix the highlighted geometry",
                        path_buf.display(),
                        self.validation_issues.len()
                    );
                }
            }
            Err(err) => {
                self.status_message = format!("Could not open pattern: {err}");
            }
        }
    }

    fn save_path(&mut self, path: &str) {
        let path_buf = PathBuf::from(path.trim());
        if path.trim().is_empty() {
            self.status_message = "Enter a path to save.".to_owned();
            return;
        }
        match self.pattern.save(&path_buf) {
            Ok(()) => {
                self.pattern_path = Some(path_buf.clone());
                self.dirty = false;
                self.modal = None;
                self.status_message = format!("Saved {}", path_buf.display());
            }
            Err(err) => {
                self.status_message = format!("Could not save pattern: {err}");
            }
        }
    }

    fn save_to_library_from_app(&mut self) {
        let name = self.library_name.trim().to_owned();
        let name = if name.is_empty() {
            self.pattern.name.clone()
        } else {
            name
        };
        let dir = self.library_dir.clone();
        match save_to_library(&self.pattern, &dir, Some(&name), true) {
            Ok(entry) => {
                self.status_message = format!("Saved '{}' to library {}", entry.name, entry.path);
                self.library_error = None;
                self.refresh_library();
                self.modal = None;
            }
            Err(err) => {
                self.library_error = Some(err.to_string());
                self.status_message = format!("Could not save to library: {err}");
            }
        }
    }

    fn open_from_library(&mut self, name: &str) {
        let dir = self.library_dir.clone();
        match load_from_library(&dir, name) {
            Ok(pattern) => {
                self.pattern_path = None;
                let can_sim = !self.headless && validation_issues(&pattern).is_empty();
                self.replace_pattern(pattern, can_sim);
                self.modal = None;
                self.status_message = format!("Opened library pattern '{name}'");
            }
            Err(err) => {
                self.library_error = Some(err.to_string());
                self.status_message = format!("Could not open library pattern: {err}");
            }
        }
    }

    fn remove_from_library_in_app(&mut self, name: &str) {
        let dir = self.library_dir.clone();
        match remove_from_library(&dir, name) {
            Ok(path) => {
                self.status_message = format!("Removed library pattern {}", path.display());
                self.library_error = None;
                self.refresh_library();
            }
            Err(err) => {
                self.library_error = Some(err.to_string());
                self.status_message = format!("Could not remove library pattern: {err}");
            }
        }
    }

    fn apply_grade_set(&mut self, base: GradeSize, spacing_mm: f64) -> Result<String, String> {
        let source = self
            .grade_source
            .clone()
            .unwrap_or_else(|| self.pattern.clone());
        let before = self.pattern.clone();
        match grade_set(&mut self.pattern, base, &GradeSize::ALL, spacing_mm) {
            Ok(()) => {
                self.selected_piece = Some(0);
                self.selected_sewing = None;
                self.selected_vertex = None;
                self.view.initialized = false;
                let message = format!(
                    "Graded all {} sizes from {} as one nest: {} pieces in one edit",
                    GradeSize::ALL.len(),
                    base.label(),
                    self.pattern.pieces.len()
                );
                self.on_pattern_edited(&message);
                self.grade_source = Some(source);
                self.grade_status = message.clone();
                Ok(message)
            }
            Err(err) => {
                self.pattern = before;
                Err(err.to_string())
            }
        }
    }

    fn mirror_selected_piece(&mut self) {
        let Some(index) = self.selected_piece else {
            return;
        };
        let Some(piece) = self.pattern.pieces.get(index) else {
            return;
        };
        let piece_id = piece.id.clone();
        let before = self.pattern.clone();
        match mirror_piece(&mut self.pattern, &piece_id) {
            Ok(()) => self.on_pattern_edited(&format!(
                "Mirrored piece '{piece_id}' about its vertical centre line in one edit"
            )),
            Err(err) => {
                self.pattern = before;
                self.reject_edit(
                    format!("Could not mirror piece: {err}"),
                    Some(piece_id),
                    None,
                );
            }
        }
    }

    fn duplicate_selected_piece(&mut self) {
        let Some(index) = self.selected_piece else {
            return;
        };
        let Some(piece) = self.pattern.pieces.get(index) else {
            return;
        };
        let piece_id = piece.id.clone();
        let name = self.piece_duplicate_name.trim().to_owned();
        if name.is_empty() {
            self.status_message = "Type a new piece name before duplicating.".to_owned();
            return;
        }
        let mut n = 2;
        let mut new_id = format!("{piece_id}-copy");
        while self.pattern.pieces.iter().any(|p| p.id == new_id) {
            n += 1;
            new_id = format!("{piece_id}-copy-{n}");
        }
        let before = self.pattern.clone();
        match duplicate_piece(&mut self.pattern, &piece_id, &new_id, &name) {
            Ok(()) => {
                self.piece_duplicate_name.clear();
                self.selected_piece = Some(self.pattern.pieces.len().saturating_sub(1));
                self.on_pattern_edited(&format!(
                    "Duplicated piece '{piece_id}' as '{new_id}' (\"{name}\") in one edit"
                ));
            }
            Err(err) => {
                self.pattern = before;
                self.reject_edit(
                    format!("Could not duplicate piece: {err}"),
                    Some(piece_id),
                    None,
                );
            }
        }
    }

    /// Parse the Export modal mesh-density controls into core processing options.
    fn export_process_options(&self) -> Result<MeshProcessOptions, String> {
        let decimate = self.export_decimate_triangles.trim();
        let decimate_triangles = if decimate.is_empty() {
            None
        } else {
            match decimate.parse::<usize>() {
                Ok(value) if value >= 4 => Some(value),
                _ => {
                    return Err(
                        "Decimate triangle target must be a whole number of 4 or more.".to_owned(),
                    )
                }
            }
        };
        let target_edge = self.export_target_edge_mm.trim();
        let target_edge_mm = if target_edge.is_empty() {
            None
        } else {
            match target_edge.parse::<f64>() {
                Ok(value) if value.is_finite() && value > 0.0 => Some(value),
                _ => {
                    return Err(
                        "Remesh target edge must be a positive number of millimetres.".to_owned(),
                    )
                }
            }
        };
        let options = MeshProcessOptions {
            decimate_triangles,
            remesh: if self.export_remesh_uniform {
                RemeshMode::Uniform
            } else {
                RemeshMode::None
            },
            target_edge_mm,
        };
        options
            .validate()
            .map_err(|err| format!("Mesh density settings: {err}"))?;
        Ok(options)
    }

    /// Fabric-paint settings for the textured export formats, from the chosen fabric preset
    /// and paint pattern.
    fn export_fabric_paint(&self) -> FabricPaint {
        let base = self.settings.fabric.material().base_color;
        let to_srgb = |c: f32| -> u8 {
            let v = if c <= 0.003_130_8 {
                12.92 * c
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            };
            (v.clamp(0.0, 1.0) * 255.0).round() as u8
        };
        let base_color = [to_srgb(base[0]), to_srgb(base[1]), to_srgb(base[2])];
        let accent_color = base_color.map(|c| c.saturating_sub(70).max(24));
        FabricPaint {
            pattern: self.export_fabric_pattern,
            base_color,
            accent_color,
            stripe_width: 0.30,
            stripe_spacing: 0.60,
            size: 512,
        }
    }

    fn export_to(&mut self, format: ExportFormat, path: &Path) -> Result<String, String> {
        let Some(result) = &self.result else {
            return Err("Run a simulation before exporting.".to_owned());
        };
        let rigged;
        let result = if self.settings.rig_animation
            && result.rig.is_none()
            && matches!(format, ExportFormat::Gltf | ExportFormat::Glb)
        {
            let mut copy = result.clone();
            copy.rig = Some(muslin_core::generate_rig(&copy));
            rigged = copy;
            &rigged
        } else {
            result
        };
        let display = path.display();
        let mesh_state = self.export_mesh_state;
        let process = self.export_process_options()?;
        let uv_edit = self.pattern.uv_edit.clone();
        let obj_options = ObjOptions {
            process: process.clone(),
            uv_edit: uv_edit.clone(),
            mesh_state,
            ..ObjOptions::default()
        };
        let gltf_options = GltfOptions {
            process,
            uv_edit,
            mesh_state,
            ..GltfOptions::default()
        };
        let paint = self.export_fabric_paint();
        let message = match format {
            ExportFormat::Obj => muslin_core::export::write_obj_with_options(
                result,
                path,
                &obj_options,
            )
            .map(|bytes| {
                format!(
                    "Exported OBJ to {display} ({bytes} bytes, {} mesh)",
                    mesh_state.as_str()
                )
            }),
            ExportFormat::Retopo => {
                let target_quads = if self.export_retopo_quads.trim().is_empty() {
                    None
                } else {
                    match self.export_retopo_quads.trim().parse::<usize>() {
                        Ok(value) if value >= 4 => Some(value),
                        _ => {
                            return Err("Retopo quad budget must be a whole number of 4 or more."
                                .to_owned())
                        }
                    }
                };
                write_retopo_obj_with_options(
                    result,
                    path,
                    &RetopoOptions {
                        target_quads,
                        ..RetopoOptions::default()
                    },
                )
                .map(|bytes| {
                    format!(
                        "Exported all-quad retopo OBJ to {display} ({bytes} bytes{})",
                        target_quads
                            .map(|value| format!(", quad budget {value}"))
                            .unwrap_or_default()
                    )
                })
            }
            ExportFormat::Fbx => write_fbx_with_options(result, path, &obj_options)
                .map(|bytes| format!("Exported ASCII FBX to {display} ({bytes} bytes)")),
            ExportFormat::FbxBinary => {
                muslin_core::write_fbx_binary_with_options(result, path, &obj_options).map(|bytes| {
                    format!("Exported binary FBX 7.4 (mesh, rig, skin, clips) to {display} ({bytes} bytes)")
                })
            }
            ExportFormat::Gltf => write_gltf(result, path, &gltf_options).map(|bytes| {
                format!(
                    "Exported glTF to {display} ({bytes} bytes, {} mesh)",
                    mesh_state.as_str()
                )
            }),
            ExportFormat::Glb => write_glb(result, path, &gltf_options).map(|bytes| {
                format!(
                    "Exported GLB to {display} ({bytes} bytes, {} mesh)",
                    mesh_state.as_str()
                )
            }),
            ExportFormat::TexturedObj => {
                write_obj_with_texture(result, path, &obj_options, &paint).map(|outcome| {
                    let mtl = path.with_extension("mtl");
                    let stem = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("muslin");
                    let png = path.with_file_name(format!("{stem}_texture.png"));
                    format!(
                        "Exported textured OBJ to {display} ({} bytes), {} ({} bytes) and {} ({} bytes, {:?} paint)",
                        outcome.obj.len(),
                        mtl.display(),
                        outcome.mtl.len(),
                        png.display(),
                        std::fs::metadata(&png).map(|m| m.len()).unwrap_or(0),
                        paint.pattern
                    )
                })
            }
            ExportFormat::TexturedGltf => {
                write_gltf_with_texture(result, path, &gltf_options, &paint).map(|bytes| {
                    format!(
                        "Exported textured glTF to {display} ({bytes} bytes, embedded {:?} fabric texture)",
                        paint.pattern
                    )
                })
            }
            ExportFormat::TexturedGlb => {
                write_glb_with_texture(result, path, &gltf_options, &paint).map(|bytes| {
                    format!(
                        "Exported textured GLB to {display} ({bytes} bytes, embedded {:?} fabric texture)",
                        paint.pattern
                    )
                })
            }
            ExportFormat::ObjFrames => {
                if result.frames.is_empty() {
                    Err(muslin_core::MuslinError::Export(
                        "animation cache needs a result with captured frames".to_owned(),
                    ))
                } else {
                    write_obj_frames(result, path, "cloth")
                        .map(|files| format!("Exported {} OBJ frames to {display}", files.len()))
                }
            }
            ExportFormat::AnimationCache => {
                if result.frames.is_empty() {
                    Err(muslin_core::MuslinError::Export(
                        "animation cache needs a result with captured frames".to_owned(),
                    ))
                } else {
                    write_animation_cache(result, path).map(|bytes| {
                        format!("Exported animation cache to {display} ({bytes} bytes)")
                    })
                }
            }
        }
        .map_err(|err| format!("Could not export {}: {err}", format.label()))?;
        let mut message = message;
        if format.is_cloth_mesh() {
            if let Ok(diag) = export_diagnostics(result, &obj_options) {
                let m = &diag.mesh;
                let report = format!(
                    "mesh density: {} triangles ({} -> {}), {} vertices ({} -> {}), UV stretch {:.4}, UV area {:.4}, method {}",
                    m.output_triangles,
                    m.before.triangles,
                    m.after.triangles,
                    m.output_vertices,
                    m.before.vertices,
                    m.after.vertices,
                    m.after.uv_stretch_error_mean,
                    m.after.uv_area_error_mean,
                    m.method
                );
                self.export_process_report = Some(report.clone());
                message = format!("{message}; {report}");
            }
        }
        self.modal = None;
        self.status_message = message.clone();
        Ok(message)
    }

    fn export_from_dialog(&mut self, path: &str) {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            self.status_message = "Enter an export path.".to_owned();
            return;
        }
        let format = self.export_format;
        if let Err(err) = self.export_to(format, &PathBuf::from(trimmed)) {
            self.status_message = err;
        }
    }

    fn add_panel_quick(&mut self) {
        let max_x = self
            .pattern
            .pieces
            .iter()
            .flat_map(|piece| piece.outline.segments.iter())
            .map(|seg| match &seg.geometry {
                SegmentGeometry::Line { to } => to.x,
                SegmentGeometry::Cubic { to, .. } => to.x,
            })
            .fold(0.0_f64, f64::max)
            .max(0.0);
        let mut index = self.pattern.pieces.len() + 1;
        let id = loop {
            let candidate = format!("panel_{index}");
            if !self.pattern.pieces.iter().any(|p| p.id == candidate) {
                break candidate;
            }
            index += 1;
        };
        let before = self.pattern.clone();
        let name = format!("Panel {index}");
        if let Err(err) = add_rectangular_panel(
            &mut self.pattern,
            &id,
            Some(&name),
            300.0,
            420.0,
            max_x + 100.0,
            0.0,
        ) {
            self.pattern = before;
            self.status_message = format!("Could not add panel: {err}");
            return;
        }
        self.selected_piece = self.pattern.pieces.iter().position(|p| p.id == id);
        self.selected_vertex = None;
        self.selected_sewing = None;
        self.on_pattern_edited(&format!("Added panel '{name}'"));
    }

    fn add_sewing_from_form(&mut self) {
        let form = self.sewing_form.clone();
        if form.piece_a.trim().is_empty()
            || form.seam_a.trim().is_empty()
            || form.piece_b.trim().is_empty()
            || form.seam_b.trim().is_empty()
        {
            self.status_message = "Fill in both pieces and both seam lines.".to_owned();
            return;
        }
        let stage = if form.stage.trim().is_empty() {
            0
        } else {
            match form.stage.trim().parse::<u32>() {
                Ok(value) if value <= 999 => value,
                _ => {
                    self.status_message =
                        "Sewing stage must be a whole number from 0 to 999.".to_owned();
                    return;
                }
            }
        };
        let parse_step = |text: &str, label: &str| -> Result<Option<usize>, String> {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            match trimmed.parse::<usize>() {
                Ok(value) if value >= 1 => Ok(Some(value)),
                _ => Err(format!("{label} must be a whole number of 1 or more.")),
            }
        };
        let start_step = match parse_step(&form.start_step, "Sewing start step") {
            Ok(value) => value,
            Err(message) => {
                self.status_message = message;
                return;
            }
        };
        let release_step = match parse_step(&form.release_step, "Sewing release step") {
            Ok(value) => value,
            Err(message) => {
                self.status_message = message;
                return;
            }
        };
        if let (Some(start), Some(release)) = (start_step, release_step) {
            if release <= start {
                self.status_message =
                    "Sewing release step must be greater than the start step.".to_owned();
                return;
            }
        }
        let mut index = self.pattern.sewing.len() + 1;
        let id = loop {
            let candidate = format!("sew-{index}");
            if !self.pattern.sewing.iter().any(|s| s.id == candidate) {
                break candidate;
            }
            index += 1;
        };
        let relation = SewingRelation {
            id: id.clone(),
            name: format!("{} to {}", form.seam_a, form.seam_b),
            a: SeamRef {
                piece: form.piece_a.trim().to_owned(),
                seam: form.seam_a.trim().to_owned(),
            },
            b: SeamRef {
                piece: form.piece_b.trim().to_owned(),
                seam: form.seam_b.trim().to_owned(),
            },
            reverse_b: form.reverse_b,
            ease: form.ease,
            stage,
            start_step,
            release_step,
        };
        let before = self.pattern.clone();
        match add_sewing(&mut self.pattern, relation) {
            Ok(_) => {
                self.selected_sewing = self.pattern.sewing.len().checked_sub(1);
                self.modal = None;
                self.on_pattern_edited(&format!("Added sewing relation '{id}'"));
            }
            Err(err) => {
                self.pattern = before;
                self.status_message = format!("Could not add sewing: {err}");
            }
        }
    }

    fn parse_mm(value: &str, field: &str) -> Result<f64, String> {
        value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("{field} must be a number"))
    }

    fn tack_target_from_form(&self, form: &TackForm) -> Result<TackTarget, String> {
        let target_piece = form.target_piece.trim().to_owned();
        if target_piece.is_empty() {
            return Err("target piece is required".to_owned());
        }
        Ok(match form.kind {
            TackTargetKind::Point => TackTarget::Point {
                piece: target_piece,
                at: PVec2::new(
                    Self::parse_mm(&form.tx, "target X")?,
                    Self::parse_mm(&form.ty, "target Y")?,
                ),
            },
            TackTargetKind::Line => TackTarget::Line {
                piece: target_piece,
                start: PVec2::new(
                    Self::parse_mm(&form.lx1, "line start X")?,
                    Self::parse_mm(&form.ly1, "line start Y")?,
                ),
                end: PVec2::new(
                    Self::parse_mm(&form.lx2, "line end X")?,
                    Self::parse_mm(&form.ly2, "line end Y")?,
                ),
            },
            TackTargetKind::EdgeSegment => {
                let segment = form.edge_segment.trim().to_owned();
                if segment.is_empty() {
                    return Err("edge segment id is required".to_owned());
                }
                TackTarget::Edge {
                    piece: target_piece,
                    segment: Some(segment),
                    seam: None,
                }
            }
            TackTargetKind::EdgeSeam => {
                let seam = form.edge_seam.trim().to_owned();
                if seam.is_empty() {
                    return Err("seam line id is required".to_owned());
                }
                TackTarget::Edge {
                    piece: target_piece,
                    segment: None,
                    seam: Some(seam),
                }
            }
        })
    }

    /// Add a new tack, or save the tack being edited, as one validated edit.
    fn add_tack_from_form(&mut self) {
        let form = self.tack_form.clone();
        let parsed = (|| -> Result<Tack, String> {
            if form.id.trim().is_empty() {
                return Err("tack id must not be empty".to_owned());
            }
            if form.piece.trim().is_empty() || form.target_piece.trim().is_empty() {
                return Err("piece and target piece are required".to_owned());
            }
            let at = PVec2::new(
                Self::parse_mm(&form.ax, "point X")?,
                Self::parse_mm(&form.ay, "point Y")?,
            );
            let target = self.tack_target_from_form(&form)?;
            Ok(Tack {
                id: form
                    .editing
                    .clone()
                    .unwrap_or_else(|| form.id.trim().to_owned()),
                name: form.id.trim().to_owned(),
                piece_a: form.piece.trim().to_owned(),
                at_a: at,
                target,
                release_step: None,
            })
        })();
        let mut tack = match parsed {
            Ok(tack) => tack,
            Err(err) => {
                self.status_message = format!("Could not save tack: {err}");
                return;
            }
        };
        if let Some(existing) = self
            .pattern
            .tacks
            .iter()
            .find(|t| Some(&t.id) == form.editing.as_ref())
        {
            tack.release_step = existing.release_step;
        }
        let before = self.pattern.clone();
        let result: Result<(), String> = if form.editing.is_some() {
            set_tack(&mut self.pattern, tack.clone()).map_err(|err| err.to_string())
        } else {
            add_tack(&mut self.pattern, tack.clone())
                .map(|_| ())
                .map_err(|err| err.to_string())
        };
        if let Err(err) = result {
            self.pattern = before;
            self.status_message = format!("Could not save tack: {err}");
            return;
        }
        self.modal = None;
        let verb = if form.editing.is_some() {
            format!("Updated tack '{}'", tack.id)
        } else {
            "Added tack".to_owned()
        };
        self.on_pattern_edited(&verb);
    }

    /// Open the tack modal to edit an existing tack, with its target kept as a point, line,
    /// outline edge or seam line.
    fn open_edit_tack_modal(&mut self, tack_id: &str) {
        let Some(tack) = self
            .pattern
            .tacks
            .iter()
            .find(|tack| tack.id == tack_id)
            .cloned()
        else {
            return;
        };
        let mut form = TackForm {
            editing: Some(tack.id.clone()),
            id: tack.id.clone(),
            piece: tack.piece_a.clone(),
            ax: format!("{:.1}", tack.at_a.x),
            ay: format!("{:.1}", tack.at_a.y),
            target_piece: String::new(),
            kind: TackTargetKind::Point,
            tx: String::new(),
            ty: String::new(),
            lx1: String::new(),
            ly1: String::new(),
            lx2: String::new(),
            ly2: String::new(),
            edge_segment: String::new(),
            edge_seam: String::new(),
        };
        match &tack.target {
            TackTarget::Point { piece, at } => {
                form.target_piece = piece.clone();
                form.kind = TackTargetKind::Point;
                form.tx = format!("{:.1}", at.x);
                form.ty = format!("{:.1}", at.y);
            }
            TackTarget::Line { piece, start, end } => {
                form.target_piece = piece.clone();
                form.kind = TackTargetKind::Line;
                form.lx1 = format!("{:.1}", start.x);
                form.ly1 = format!("{:.1}", start.y);
                form.lx2 = format!("{:.1}", end.x);
                form.ly2 = format!("{:.1}", end.y);
            }
            TackTarget::Edge {
                piece,
                segment,
                seam,
            } => {
                form.target_piece = piece.clone();
                if let Some(seam) = seam {
                    form.kind = TackTargetKind::EdgeSeam;
                    form.edge_seam = seam.clone();
                } else {
                    form.kind = TackTargetKind::EdgeSegment;
                    form.edge_segment = segment.clone().unwrap_or_default();
                }
            }
        }
        if form.target_piece.is_empty() {
            form.target_piece = tack.piece_a.clone();
        }
        self.tack_form = form;
        self.modal = Some(ModalKind::AddTack);
    }

    fn add_pleat_from_form(&mut self) {
        let form = self.pleat_form.clone();
        let parsed = (|| -> Result<Pleat, String> {
            if form.id.trim().is_empty() {
                return Err("pleat id must not be empty".to_owned());
            }
            if form.piece.trim().is_empty() {
                return Err("piece is required".to_owned());
            }
            Ok(Pleat {
                id: form.id.trim().to_owned(),
                name: form.id.trim().to_owned(),
                piece: form.piece.trim().to_owned(),
                start: PVec2::new(
                    Self::parse_mm(&form.sx, "start X")?,
                    Self::parse_mm(&form.sy, "start Y")?,
                ),
                end: PVec2::new(
                    Self::parse_mm(&form.ex, "end X")?,
                    Self::parse_mm(&form.ey, "end Y")?,
                ),
                width_mm: Self::parse_mm(&form.width, "width")?,
                depth_mm: Self::parse_mm(&form.depth, "depth")?,
                kind: form.kind,
                count: form.count,
                spacing_mm: Self::parse_mm(&form.spacing, "spacing")
                    .unwrap_or(0.0)
                    .max(0.0),
                fold_direction: form.fold_direction.clamp(-1, 1),
            })
        })();
        let pleat = match parsed {
            Ok(pleat) => pleat,
            Err(err) => {
                self.status_message = format!("Could not add pleat: {err}");
                return;
            }
        };
        if let Err(err) = add_pleat(&mut self.pattern, pleat) {
            self.status_message = format!("Could not add pleat: {err}");
            return;
        }
        self.modal = None;
        self.on_pattern_edited("Added pleat");
    }

    fn open_add_tack_modal(&mut self) {
        let selected = self
            .selected_piece
            .and_then(|index| self.pattern.pieces.get(index));
        let piece = selected.map(|p| p.id.clone()).unwrap_or_default();
        let target_piece = self
            .pattern
            .pieces
            .iter()
            .find(|p| p.id != piece)
            .map(|p| p.id.clone())
            .unwrap_or_else(|| piece.clone());
        let (ax, ay, mut tx, mut ty) = selected
            .map(|p| {
                let center = polygon_centroid(&sample_path(&p.outline, 8));
                (
                    format!("{:.1}", center.x),
                    format!("{:.1}", center.y),
                    format!("{:.1}", center.x),
                    format!("{:.1}", center.y),
                )
            })
            .unwrap_or_else(|| (String::new(), String::new(), String::new(), String::new()));
        let mut index = self.pattern.tacks.len() + 1;
        let id = loop {
            let candidate = format!("tack-{index}");
            if !self.pattern.tacks.iter().any(|t| t.id == candidate) {
                break candidate;
            }
            index += 1;
        };
        let mut mode_line = false;
        let mut lx1 = String::new();
        let mut ly1 = String::new();
        let mut lx2 = String::new();
        let mut ly2 = String::new();
        let mut edge_segment = String::new();
        let mut edge_seam = String::new();
        if let Some(target) = self.pattern.pieces.iter().find(|p| p.id == target_piece) {
            let center = polygon_centroid(&sample_path(&target.outline, 8));
            tx = format!("{:.1}", center.x);
            ty = format!("{:.1}", center.y);
            let half = 80.0;
            lx1 = format!("{:.1}", center.x - half);
            ly1 = format!("{:.1}", center.y);
            lx2 = format!("{:.1}", center.x + half);
            ly2 = format!("{:.1}", center.y);
            mode_line = !self.pattern.pleats.is_empty();
            edge_segment = target
                .outline
                .segments
                .first()
                .map(|seg| seg.id.clone())
                .unwrap_or_default();
            edge_seam = target
                .seam_lines
                .first()
                .map(|seam| seam.id.clone())
                .unwrap_or_default();
        }
        self.tack_form = TackForm {
            editing: None,
            id,
            piece,
            ax,
            ay,
            target_piece,
            kind: if mode_line {
                TackTargetKind::Line
            } else {
                TackTargetKind::Point
            },
            tx,
            ty,
            lx1,
            ly1,
            lx2,
            ly2,
            edge_segment,
            edge_seam,
        };
        self.modal = Some(ModalKind::AddTack);
    }

    fn open_add_pleat_modal(&mut self) {
        let selected = self
            .selected_piece
            .and_then(|index| self.pattern.pieces.get(index));
        let piece = selected.map(|p| p.id.clone()).unwrap_or_default();
        let mut sx = String::new();
        let mut sy = String::new();
        let mut ex = String::new();
        let mut ey = String::new();
        if let Some(piece) = selected {
            let pts = sample_path(&piece.outline, 8);
            let mut x0 = f64::INFINITY;
            let mut x1 = f64::NEG_INFINITY;
            let mut y0 = f64::INFINITY;
            let mut y1 = f64::NEG_INFINITY;
            for p in &pts {
                x0 = x0.min(p.x);
                x1 = x1.max(p.x);
                y0 = y0.min(p.y);
                y1 = y1.max(p.y);
            }
            let cx = (x0 + x1) * 0.5;
            sx = format!("{cx:.1}");
            ex = format!("{cx:.1}");
            sy = format!("{:.1}", y0 + (y1 - y0) * 0.2);
            ey = format!("{:.1}", y0 + (y1 - y0) * 0.8);
        }
        let mut index = self.pattern.pleats.len() + 1;
        let id = loop {
            let candidate = format!("pleat-{index}");
            if !self.pattern.pleats.iter().any(|p| p.id == candidate) {
                break candidate;
            }
            index += 1;
        };
        self.pleat_form = PleatForm {
            id,
            piece,
            sx,
            sy,
            ex,
            ey,
            width: "50".to_owned(),
            depth: "15".to_owned(),
            spacing: "0".to_owned(),
            kind: PleatKind::Knife,
            count: 1,
            fold_direction: 1,
        };
        self.modal = Some(ModalKind::AddPleat);
    }

    fn draw_modal(&mut self, ctx: &egui::Context) {
        let Some(kind) = self.modal else {
            return;
        };
        #[derive(PartialEq)]
        enum Action {
            None,
            Close,
            Open,
            Save,
            New(TemplateKind),
            AddSewing,
            ExportObj,
            AddTack,
            AddPleat,
            LibraryOpen(String),
            LibraryRemove(String),
            LibrarySave,
            SaveToLibrary,
            ConfirmSave,
            ConfirmDiscard,
            ConfirmCancel,
            ImportPattern,
            OpenRunLink,
            CopyRunLink,
            SaveShareBase,
            CreateShortLink,
            CopyShortLink,
            ReopenShareHistory(usize),
            ClearShareHistory,
        }
        let mut action = Action::None;
        let title = match kind {
            ModalKind::Open => "Open pattern",
            ModalKind::Save => "Save pattern",
            ModalKind::New => "New pattern",
            ModalKind::AddSewing => "Sew two seams",
            ModalKind::ExportObj => "Export",
            ModalKind::AddTack => {
                if self.tack_form.editing.is_some() {
                    "Edit tack"
                } else {
                    "Add tack"
                }
            }
            ModalKind::AddPleat => "Add pleat",
            ModalKind::Library => "Pattern library",
            ModalKind::ImportPattern => "Import SVG or DXF pattern",
            ModalKind::RunLink => "Run link",
            ModalKind::ConfirmDiscard => "Unsaved changes",
        };
        let screen = ctx.content_rect();
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::unique("muslin-modal-backdrop"),
        ))
        .rect_filled(screen, 0.0, overlay_backdrop());
        egui::Window::new(title)
            .title_bar(false)
            .fade_in(false)
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(420.0)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(title)
                            .size(TEXT_TITLE_SMALL)
                            .strong()
                            .color(text()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, "x", "Close dialog", false, true).clicked() {
                            action = Action::Close;
                        }
                    });
                });
                ui.add_space(SPACE_SM);
                match kind {
                    ModalKind::New => {
                        ui.label(RichText::new("Start from a built-in template").color(muted()));
                        ui.add_space(8.0);
                        if action_button(ui, "layers", "T-shirt on avatar", true, true).clicked() {
                            action = Action::New(TemplateKind::Tshirt);
                        }
                        ui.add_space(4.0);
                        if action_button(ui, "layers", "Layered outfit on avatar", false, true)
                            .clicked()
                        {
                            action = Action::New(TemplateKind::Layered);
                        }
                        ui.add_space(4.0);
                        if action_button(ui, "spline", "Two-panel drape", false, true).clicked() {
                            action = Action::New(TemplateKind::Drape);
                        }
                        ui.add_space(4.0);
                        if action_button(ui, "box", "Single panel", false, true).clicked() {
                            action = Action::New(TemplateKind::Panel);
                        }
                    }
                    ModalKind::Open | ModalKind::Save => {
                        let hint = match kind {
                            ModalKind::Open => "Pattern file path",
                            ModalKind::Save => "Save As: destination .muslin path",
                            _ => "",
                        };
                        ui.label(RichText::new(hint).color(muted()));
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.modal_path)
                                .desired_width(f32::INFINITY)
                                .font(FontId::new(12.0, FontFamily::Monospace)),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let label = match kind {
                                ModalKind::Open => "Open",
                                ModalKind::Save => "Save As",
                                _ => "",
                            };
                            if action_button(ui, "check", label, true, true).clicked() {
                                action = match kind {
                                    ModalKind::Open => Action::Open,
                                    ModalKind::Save => Action::Save,
                                    _ => Action::None,
                                };
                            }
                            if action_button(ui, "x", "Cancel", false, true).clicked() {
                                action = Action::Close;
                            }
                        });
                        if kind == ModalKind::Save {
                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Reuse: save to the pattern library")
                                    .size(TEXT_CAPTION)
                                    .color(muted()),
                            );
                            ui.add_space(2.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.library_name)
                                    .hint_text("Library name")
                                    .desired_width(f32::INFINITY),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Library folder: {}",
                                    self.library_dir.display()
                                ))
                                .size(TEXT_CAPTION)
                                .color(faint()),
                            );
                            ui.add_space(4.0);
                            if action_button(ui, "library", "Save to library", false, true)
                                .clicked()
                            {
                                action = Action::SaveToLibrary;
                            }
                        }
                    }
                    ModalKind::Library => {
                        ui.label(
                            RichText::new(format!(
                                "Library folder: {}",
                                self.library_dir.display()
                            ))
                            .size(TEXT_CAPTION)
                            .color(faint()),
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new("Save current pattern").size(TEXT_CAPTION).color(muted()));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.library_name)
                                    .hint_text("Library name")
                                    .desired_width(240.0),
                            );
                            if action_button(ui, "library", "Save", false, true).clicked() {
                                action = Action::LibrarySave;
                            }
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "{} saved pattern(s)",
                                self.library_entries.len()
                            ))
                            .size(TEXT_CAPTION)
                            .color(muted()),
                        );
                        if let Some(err) = &self.library_error {
                            ui.label(RichText::new(err).size(TEXT_CAPTION).color(danger()));
                        }
                        if self.library_entries.is_empty() {
                            ui.label(
                                RichText::new(
                                    "No saved patterns yet. Save the current pattern to reuse it later.",
                                )
                                .size(TEXT_CAPTION)
                                .color(faint()),
                            );
                        }
                        let entries = self.library_entries.clone();
                        egui::ScrollArea::vertical()
                            .id_salt("library-scroll")
                            .max_height(220.0)
                            .show(ui, |ui| {
                                for entry in &entries {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {} pieces · {} sewing",
                                                entry.name, entry.piece_count, entry.sewing_count
                                            ))
                                            .size(TEXT_CAPTION)
                                            .color(text()),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if icon_button(
                                                    ui,
                                                    "trash-2",
                                                    "Remove from library",
                                                    false,
                                                    true,
                                                )
                                                .clicked()
                                                {
                                                    action =
                                                        Action::LibraryRemove(entry.file.clone());
                                                }
                                                if action_button(
                                                    ui,
                                                    "folder-open",
                                                    "Open",
                                                    false,
                                                    true,
                                                )
                                                .clicked()
                                                {
                                                    action =
                                                        Action::LibraryOpen(entry.file.clone());
                                                }
                                            },
                                        );
                                    });
                                }
                            });
                        ui.add_space(8.0);
                        if action_button(ui, "x", "Close", false, true).clicked() {
                            action = Action::Close;
                        }
                    }
                    ModalKind::ImportPattern => {
                        ui.label(
                            RichText::new(
                                "Read pattern pieces, holes, and grain lines from an SVG or DXF file. Matching piece edges become seam lines and sewing relations.",
                            )
                            .size(TEXT_CAPTION)
                            .color(muted()),
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new("Source file (.svg or .dxf)").size(TEXT_CAPTION).color(faint()));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.pattern_import_path)
                                .desired_width(f32::INFINITY)
                                .font(FontId::new(12.0, FontFamily::Monospace)),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Scale").size(TEXT_CAPTION).color(faint()));
                            ui.add(
                                egui::DragValue::new(&mut self.pattern_import_scale)
                                    .speed(0.05)
                                    .range(0.1..=100.0)
                                    .suffix("x"),
                            );
                            ui.add_space(12.0);
                            ui.label(RichText::new("Layer").size(TEXT_CAPTION).color(faint()));
                            ui.add(
                                egui::DragValue::new(&mut self.pattern_import_layer)
                                    .speed(1.0)
                                    .range(0..=15),
                            );
                        });
                        ui.add_space(4.0);
                        checkbox(
                            ui,
                            &mut self.pattern_import_sew,
                            "Find matching piece edges and sew them",
                        );
                        if let Some(error) = &self.pattern_import_error {
                            ui.add_space(4.0);
                            ui.label(RichText::new(error).size(TEXT_CAPTION).color(danger()));
                        }
                        if let Some(note) = &self.pattern_import_note {
                            ui.add_space(4.0);
                            ui.label(RichText::new(note).size(TEXT_CAPTION).color(muted()));
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if action_button(ui, "upload", "Import", true, true).clicked() {
                                action = Action::ImportPattern;
                            }
                            if action_button(ui, "x", "Cancel", false, true).clicked() {
                                action = Action::Close;
                            }
                        });
                    }
                    ModalKind::RunLink => {
                        if !self.share_state_loaded {
                            self.share_base = crate::share_links::load_share_base();
                            self.share_history = crate::share_links::load_history();
                            self.share_state_loaded = true;
                        }
                        ui.label(
                            RichText::new(
                                "Open a saved run link: the pattern, run settings, body size, pose, custom measurements and imported avatar come with it.",
                            )
                            .color(muted()),
                        );
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::multiline(&mut self.modal_path)
                                .desired_width(f32::INFINITY)
                                .desired_rows(3)
                                .font(FontId::new(12.0, FontFamily::Monospace))
                                .hint_text("Paste a #run=v3p. link or full URL"),
                        );
                        if let Some(error) = &self.run_link_error {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(error)
                                    .size(TEXT_CAPTION)
                                    .color(danger()),
                            );
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if action_button(ui, "download", "Open run link", true, true).clicked() {
                                action = Action::OpenRunLink;
                            }
                            if action_button(ui, "path", "Copy current run link", false, true).clicked() {
                                action = Action::CopyRunLink;
                            }
                            if action_button(ui, "x", "Cancel", false, true).clicked() {
                                action = Action::Close;
                            }
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.label(
                            RichText::new("Short link (optional server)")
                                .size(TEXT_CAPTION)
                                .color(muted()),
                        );
                        ui.label(
                            RichText::new(format!(
                                "A small muslin-share-server stores this run link behind a short id: POST /api/share creates it and GET /<id> returns it. With no base URL configured, or when the server cannot be reached, the long #run=v3p link stays the fallback. The desktop client speaks plain http:// only. History is stored in {}.",
                                crate::share_links::history_file_path().display()
                            ))
                            .size(TEXT_CAPTION)
                            .color(faint()),
                        );
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Server base").size(TEXT_MICRO).color(faint()));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.share_base)
                                    .desired_width(240.0)
                                    .hint_text("http://127.0.0.1:8787"),
                            );
                            if action_button(ui, "check", "Save base", false, true).clicked() {
                                action = Action::SaveShareBase;
                            }
                        });
                        ui.horizontal(|ui| {
                            if action_button(ui, "plus", "Create short link", false, true).clicked() {
                                action = Action::CreateShortLink;
                            }
                            if action_button(ui, "path", "Copy short link", false, !self.share_short_url.is_empty())
                                .clicked()
                            {
                                action = Action::CopyShortLink;
                            }
                        });
                        if !self.share_short_url.is_empty() {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.share_short_url)
                                    .desired_width(f32::INFINITY)
                                    .font(FontId::new(12.0, FontFamily::Monospace)),
                            );
                        }
                        if !self.share_short_msg.is_empty() {
                            ui.label(
                                RichText::new(&self.share_short_msg)
                                    .size(TEXT_CAPTION)
                                    .color(muted()),
                            );
                        }
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "Link history ({} entries)",
                                self.share_history.len()
                            ))
                            .size(TEXT_CAPTION)
                            .color(muted()),
                        );
                        if self.share_history.is_empty() {
                            ui.label(
                                RichText::new("No links in history yet. Copy a long link or create a short link.")
                                    .size(TEXT_MICRO)
                                    .color(faint()),
                            );
                        } else {
                            let mut reopen: Option<usize> = None;
                            egui::ScrollArea::vertical().max_height(128.0).show(ui, |ui| {
                                for (index, entry) in self.share_history.iter().take(12).enumerate() {
                                    ui.horizontal(|ui| {
                                        let full_summary = entry.summary();
                                        let summary: String = if full_summary.chars().count() > 52 {
                                            let mut short: String =
                                                full_summary.chars().take(51).collect();
                                            short.push('…');
                                            short
                                        } else {
                                            full_summary
                                        };
                                        ui.label(
                                            RichText::new(summary)
                                                .size(TEXT_MICRO)
                                                .color(muted()),
                                        );
                                        if action_button(ui, "rotate-ccw", "Reopen", false, true).clicked() {
                                            reopen = Some(index);
                                        }
                                    });
                                }
                            });
                            if let Some(index) = reopen {
                                action = Action::ReopenShareHistory(index);
                            }
                        }
                        ui.horizontal(|ui| {
                            if action_button(ui, "trash-2", "Clear history", false, !self.share_history.is_empty())
                                .clicked()
                            {
                                action = Action::ClearShareHistory;
                            }
                        });
                        if !self.share_history_msg.is_empty() {
                            ui.label(
                                RichText::new(&self.share_history_msg)
                                    .size(TEXT_CAPTION)
                                    .color(muted()),
                            );
                        }
                    }
                    ModalKind::ConfirmDiscard => {
                        ui.label(
                            RichText::new(format!(
                                "'{}' has unsaved changes.",
                                self.pattern.name
                            ))
                            .size(TEXT_CAPTION)
                            .color(text()),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Save before you continue, discard the changes, or cancel.")
                                .size(TEXT_CAPTION)
                                .color(muted()),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if action_button(ui, "save", "Save", true, true).clicked() {
                                action = Action::ConfirmSave;
                            }
                            if danger_button(ui, "trash-2", "Discard changes", true).clicked()
                            {
                                action = Action::ConfirmDiscard;
                            }
                            if action_button(ui, "x", "Cancel", false, true).clicked() {
                                action = Action::ConfirmCancel;
                            }
                        });
                    }
                    ModalKind::ExportObj => {
                        ui.label(
                            RichText::new(
                                "Export the current simulation result in a standard format.",
                            )
                            .color(muted()),
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new("Format").size(TEXT_CAPTION).color(faint()));
                        egui::ComboBox::from_id_salt("export-format-select")
                            .selected_text(self.export_format.label())
                            .width(380.0)
                            .show_ui(ui, |ui| {
                                for format in ExportFormat::ALL {
                                    let old = self.export_format;
                                    if ui
                                        .selectable_value(
                                            &mut self.export_format,
                                            format,
                                            format.label(),
                                        )
                                        .changed()
                                        && old != self.export_format
                                    {
                                        let base = self
                                            .pattern_path
                                            .as_ref()
                                            .map(|p| p.with_extension(""))
                                            .unwrap_or_else(|| PathBuf::from("tshirt"));
                                        self.modal_path = base
                                            .with_extension(self.export_format.extension())
                                            .display()
                                            .to_string();
                                    }
                                }
                            });
                        let has_frames = self
                            .result
                            .as_ref()
                            .is_some_and(|result| !result.frames.is_empty());
                        if matches!(
                            self.export_format,
                            ExportFormat::ObjFrames | ExportFormat::AnimationCache
                        ) {
                            ui.label(
                                RichText::new(if has_frames {
                                    format!(
                                        "{} captured frames are ready.",
                                        self.result.as_ref().map(|r| r.frames.len()).unwrap_or(0)
                                    )
                                } else {
                                    "No captured frames yet; run a simulation first.".to_owned()
                                })
                                .size(TEXT_CAPTION)
                                .color(if has_frames {
                                    muted()
                                } else {
                                    warning()
                                }),
                            );
                        }
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(self.export_format.hint())
                                .size(TEXT_CAPTION)
                                .color(muted()),
                        );
                        if matches!(
                            self.export_format,
                            ExportFormat::Obj | ExportFormat::Gltf | ExportFormat::Glb
                        ) {
                            ui.add_space(6.0);
                            ui.label(RichText::new("Mesh state").size(TEXT_CAPTION).color(faint()));
                            ui.horizontal(|ui| {
                                ui.selectable_value(
                                    &mut self.export_mesh_state,
                                    MeshState::Draped,
                                    "Draped 3D state",
                                );
                                ui.selectable_value(
                                    &mut self.export_mesh_state,
                                    MeshState::Flat,
                                    "Flat pattern",
                                );
                            });
                            ui.label(
                                RichText::new(match self.export_mesh_state {
                                    MeshState::Draped => {
                                        "Simulated cloth particle positions of the last result. Cloth mesh only: no avatar, floor, sewing thread or captured frames."
                                    }
                                    MeshState::Flat => {
                                        "Pattern rest positions in the pattern plane, Z = 0. Cloth mesh only: no drape, avatar, floor, sewing thread or animation."
                                    }
                                })
                                .size(TEXT_MICRO)
                                .color(faint()),
                            );
                            ui.label(
                                RichText::new(
                                    "Both include the seam-allowance offset outline and the cloth trims when they are set.",
                                )
                                .size(TEXT_MICRO)
                                .color(faint()),
                            );
                            if matches!(self.export_format, ExportFormat::Gltf | ExportFormat::Glb) {
                                ui.add_space(4.0);
                                checkbox(
                                    ui,
                                    &mut self.settings.rig_animation,
                                    "Include rig skeleton, skin weights, and walk/turn clips",
                                );
                            }
                        }
                        if self.export_format.is_textured() {
                            ui.add_space(6.0);
                            ui.label(RichText::new("Fabric paint texture").size(TEXT_CAPTION).color(faint()));
                            egui::ComboBox::from_id_salt("export-fabric-pattern")
                                .selected_text(format!("{:?}", self.export_fabric_pattern))
                                .width(240.0)
                                .show_ui(ui, |ui| {
                                    for pattern in [
                                        FabricPattern::Plain,
                                        FabricPattern::Stripes,
                                        FabricPattern::Checks,
                                        FabricPattern::DenimTwill,
                                    ] {
                                        ui.selectable_value(
                                            &mut self.export_fabric_pattern,
                                            pattern,
                                            format!("{pattern:?}"),
                                        );
                                    }
                                });
                            ui.label(
                                RichText::new(
                                    "Bakes a 512 px atlas from the chosen fabric preset; OBJ writes .mtl and _texture.png beside the .obj, glTF/GLB embed the PNG.",
                                )
                                .size(TEXT_MICRO)
                                .color(faint()),
                            );
                        }
                        if self.export_format.is_cloth_mesh() {
                            ui.add_space(6.0);
                            ui.label(RichText::new("Mesh density (optional)").size(TEXT_CAPTION).color(faint()));
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Decimate to").size(TEXT_MICRO).color(muted()));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.export_decimate_triangles)
                                        .desired_width(80.0)
                                        .hint_text("triangles")
                                        .font(FontId::new(12.0, FontFamily::Monospace)),
                                );
                                ui.label(RichText::new("Target edge").size(TEXT_MICRO).color(muted()));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.export_target_edge_mm)
                                        .desired_width(70.0)
                                        .hint_text("mm")
                                        .font(FontId::new(12.0, FontFamily::Monospace)),
                                );
                            });
                            checkbox(ui, &mut self.export_remesh_uniform, "Uniform remesh");
                            ui.label(
                                RichText::new(
                                    "Seam-preserving QEM decimation and uniform remesh; a manual UV edit is kept through the processing and the UV distortion is reported after export.",
                                )
                                .size(TEXT_MICRO)
                                .color(faint()),
                            );
                            if let Some(report) = &self.export_process_report {
                                ui.label(
                                    RichText::new(report)
                                        .size(TEXT_MICRO)
                                        .color(muted()),
                                );
                            }
                        }
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.modal_path)
                                .desired_width(f32::INFINITY)
                                .font(FontId::new(12.0, FontFamily::Monospace)),
                        );
                        if self.export_format == ExportFormat::Retopo {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("Quad budget (optional)")
                                    .size(TEXT_CAPTION)
                                    .color(faint()),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut self.export_retopo_quads)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("default: 3x source triangles")
                                    .font(FontId::new(12.0, FontFamily::Monospace)),
                            );
                            ui.label(
                                RichText::new(
                                    "All-quad output; seam constraints may keep the count above the target.",
                                )
                                .size(TEXT_MICRO)
                                .color(faint()),
                            );
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if action_button(ui, "download", "Export", true, true).clicked() {
                                action = Action::ExportObj;
                            }
                            if action_button(ui, "x", "Cancel", false, true).clicked() {
                                action = Action::Close;
                            }
                        });
                    }
                    ModalKind::AddTack => {
                        ui.label(
                            RichText::new(
                                "Pin a point on one piece to a point or line on another.",
                            )
                            .color(muted()),
                        );
                        ui.add_space(6.0);
                        let fields = [
                            ("Tack id", &mut self.tack_form.id),
                            ("Piece", &mut self.tack_form.piece),
                            ("Point X (mm)", &mut self.tack_form.ax),
                            ("Point Y (mm)", &mut self.tack_form.ay),
                            ("Target piece", &mut self.tack_form.target_piece),
                        ];
                        for (label, value) in fields {
                            ui.label(RichText::new(label).size(TEXT_CAPTION).color(faint()));
                            ui.add(
                                egui::TextEdit::singleline(value)
                                    .desired_width(f32::INFINITY)
                                    .font(FontId::new(12.0, FontFamily::Monospace)),
                            );
                        }
                        ui.label(RichText::new("Target kind").size(TEXT_CAPTION).color(faint()));
                        egui::ComboBox::from_id_salt("tack-target-kind")
                            .selected_text(self.tack_form.kind.label())
                            .width(f32::INFINITY)
                            .show_ui(ui, |ui| {
                                for kind in [
                                    TackTargetKind::Point,
                                    TackTargetKind::Line,
                                    TackTargetKind::EdgeSegment,
                                    TackTargetKind::EdgeSeam,
                                ] {
                                    ui.selectable_value(
                                        &mut self.tack_form.kind,
                                        kind,
                                        kind.label(),
                                    );
                                }
                            });
                        let target_fields: Vec<(&str, &mut String)> = match self.tack_form.kind {
                            TackTargetKind::Point => vec![
                                ("Target X", &mut self.tack_form.tx),
                                ("Target Y", &mut self.tack_form.ty),
                            ],
                            TackTargetKind::Line => vec![
                                ("Line start X", &mut self.tack_form.lx1),
                                ("Line start Y", &mut self.tack_form.ly1),
                                ("Line end X", &mut self.tack_form.lx2),
                                ("Line end Y", &mut self.tack_form.ly2),
                            ],
                            TackTargetKind::EdgeSegment => vec![(
                                "Edge segment id",
                                &mut self.tack_form.edge_segment,
                            )],
                            TackTargetKind::EdgeSeam => {
                                vec![("Seam line id", &mut self.tack_form.edge_seam)]
                            }
                        };
                        for (label, value) in target_fields {
                            ui.label(RichText::new(label).size(TEXT_CAPTION).color(faint()));
                            ui.add(
                                egui::TextEdit::singleline(value)
                                    .desired_width(f32::INFINITY)
                                    .font(FontId::new(12.0, FontFamily::Monospace)),
                            );
                        }
                        ui.label(
                            RichText::new(
                                "A line, edge or seam target pins the point on piece A to that whole line, not to one point.",
                            )
                            .size(TEXT_MICRO)
                            .color(faint()),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let add_label = if self.tack_form.editing.is_some() {
                                "Save tack"
                            } else {
                                "Add tack"
                            };
                            if action_button(ui, "check", add_label, true, true).clicked() {
                                action = Action::AddTack;
                            }
                            if action_button(ui, "x", "Cancel", false, true).clicked() {
                                action = Action::Close;
                            }
                        });
                    }
                    ModalKind::AddPleat => {
                        ui.label(
                            RichText::new("Fold cloth along a line across part of a piece.")
                                .color(muted()),
                        );
                        ui.add_space(6.0);
                        let fields = [
                            ("Pleat id", &mut self.pleat_form.id),
                            ("Piece", &mut self.pleat_form.piece),
                            ("Line start X (mm)", &mut self.pleat_form.sx),
                            ("Line start Y (mm)", &mut self.pleat_form.sy),
                            ("Line end X (mm)", &mut self.pleat_form.ex),
                            ("Line end Y (mm)", &mut self.pleat_form.ey),
                            ("Width (mm)", &mut self.pleat_form.width),
                            ("Depth (mm)", &mut self.pleat_form.depth),
                            ("Spacing (mm, 0 = width)", &mut self.pleat_form.spacing),
                        ];
                        for (label, value) in fields {
                            ui.label(RichText::new(label).size(TEXT_CAPTION).color(faint()));
                            ui.add(
                                egui::TextEdit::singleline(value)
                                    .desired_width(f32::INFINITY)
                                    .font(FontId::new(12.0, FontFamily::Monospace)),
                            );
                        }
                        ui.label(RichText::new("Construction").size(TEXT_CAPTION).color(faint()));
                        egui::ComboBox::from_id_salt("pleat-kind")
                            .selected_text(match self.pleat_form.kind {
                                PleatKind::Knife => "Knife pleat",
                                PleatKind::Box => "Box pleat",
                            })
                            .width(f32::INFINITY)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.pleat_form.kind,
                                    PleatKind::Knife,
                                    "Knife pleat",
                                );
                                ui.selectable_value(
                                    &mut self.pleat_form.kind,
                                    PleatKind::Box,
                                    "Box pleat",
                                );
                            });
                        ui.label(RichText::new("Repeat count").size(TEXT_CAPTION).color(faint()));
                        ui.add(
                            egui::DragValue::new(&mut self.pleat_form.count)
                                .range(1..=64)
                                .speed(1)
                                .suffix(" pleats"),
                        );
                        ui.label(RichText::new("Fold side (knife pleats)").size(TEXT_CAPTION).color(faint()));
                        egui::ComboBox::from_id_salt("pleat-fold-side")
                            .selected_text(if self.pleat_form.fold_direction >= 0 {
                                "+ side"
                            } else {
                                "- side"
                            })
                            .width(f32::INFINITY)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.pleat_form.fold_direction, 1, "+ side");
                                ui.selectable_value(&mut self.pleat_form.fold_direction, -1, "- side");
                            });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if action_button(ui, "check", "Add pleat", true, true).clicked() {
                                action = Action::AddPleat;
                            }
                            if action_button(ui, "x", "Cancel", false, true).clicked() {
                                action = Action::Close;
                            }
                        });
                    }
                    ModalKind::AddSewing => {
                        ui.label(
                            RichText::new(
                                "Map one seam line to another so the pieces sew together.",
                            )
                            .color(muted()),
                        );
                        ui.add_space(8.0);
                        let fields = [
                            ("Piece A", &mut self.sewing_form.piece_a),
                            ("Seam A", &mut self.sewing_form.seam_a),
                            ("Piece B", &mut self.sewing_form.piece_b),
                            ("Seam B", &mut self.sewing_form.seam_b),
                        ];
                        for (label, value) in fields {
                            ui.label(RichText::new(label).size(TEXT_CAPTION).color(faint()));
                            ui.add(
                                egui::TextEdit::singleline(value)
                                    .desired_width(f32::INFINITY)
                                    .font(FontId::new(12.0, FontFamily::Monospace)),
                            );
                        }
                        checkbox(ui, &mut self.sewing_form.reverse_b, "Reverse seam B");
                        ui.label(RichText::new("Stage (0 = first)").size(TEXT_CAPTION).color(faint()));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.sewing_form.stage)
                                .desired_width(f32::INFINITY)
                                .font(FontId::new(12.0, FontFamily::Monospace)),
                        );
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new("Start step (optional)").size(TEXT_CAPTION).color(faint()));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.sewing_form.start_step)
                                        .desired_width(120.0)
                                        .font(FontId::new(12.0, FontFamily::Monospace)),
                                );
                            });
                            ui.vertical(|ui| {
                                ui.label(RichText::new("Release step (optional)").size(TEXT_CAPTION).color(faint()));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.sewing_form.release_step)
                                        .desired_width(120.0)
                                        .font(FontId::new(12.0, FontFamily::Monospace)),
                                );
                            });
                        });
                        let seam_refs = {
                            let a = SeamRef {
                                piece: self.sewing_form.piece_a.trim().to_owned(),
                                seam: self.sewing_form.seam_a.trim().to_owned(),
                            };
                            let b = SeamRef {
                                piece: self.sewing_form.piece_b.trim().to_owned(),
                                seam: self.sewing_form.seam_b.trim().to_owned(),
                            };
                            (a, b)
                        };
                        let preview = preview_seam_mapping(
                            &self.pattern,
                            &seam_refs.0,
                            &seam_refs.1,
                            DEFAULT_TOLERANCE_PERCENT,
                        );
                        let mut can_add = false;
                        match &preview {
                            Ok(preview) => {
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Seam A: {:.1} mm   Seam B: {:.1} mm   Difference: {:+.1} mm ({:+.1}%)",
                                        preview.length_a_mm,
                                        preview.length_b_mm,
                                        preview.diff_mm,
                                        preview.diff_percent
                                    ))
                                    .size(TEXT_CAPTION)
                                    .color(muted()),
                                );
                                let warning_color = if preview.over_tolerance { danger() } else { muted() };
                                ui.label(
                                    RichText::new(&preview.warning)
                                        .size(TEXT_CAPTION)
                                        .color(warning_color),
                                );
                                ui.label(
                                    RichText::new("Who absorbs the difference?")
                                        .size(TEXT_CAPTION)
                                        .color(faint()),
                                );
                                egui::ComboBox::from_id_salt("sewing-ease")
                                    .selected_text(
                                        self.sewing_form
                                            .ease
                                            .map(SeamEase::label)
                                            .unwrap_or("Not chosen"),
                                    )
                                    .width(f32::INFINITY)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut self.sewing_form.ease, None, "Not chosen");
                                        for ease in [
                                            SeamEase::AEase,
                                            SeamEase::AGather,
                                            SeamEase::BEase,
                                            SeamEase::BGather,
                                        ] {
                                            ui.selectable_value(
                                                &mut self.sewing_form.ease,
                                                Some(ease),
                                                ease.label(),
                                            );
                                        }
                                    });
                                can_add = !preview.over_tolerance || self.sewing_form.ease.is_some();
                                if preview.over_tolerance && self.sewing_form.ease.is_none() {
                                    ui.label(
                                        RichText::new("Pick a side and method before adding this relation.")
                                            .size(TEXT_CAPTION)
                                            .color(danger()),
                                    );
                                }
                            }
                            Err(err) => {
                                ui.label(
                                    RichText::new(format!("Check the seam references: {err}"))
                                        .size(TEXT_CAPTION)
                                        .color(danger()),
                                );
                            }
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if action_button(ui, "scissors", "Add sewing", true, can_add).clicked() {
                                action = Action::AddSewing;
                            }
                            if action_button(ui, "x", "Cancel", false, true).clicked() {
                                action = Action::Close;
                            }
                        });
                    }
                }
            });
        match action {
            Action::None => {}
            Action::Close => self.modal = None,
            Action::Open => {
                let path = self.modal_path.clone();
                if self.dirty {
                    self.pending_action = Some(PendingAction::Open(path));
                    self.modal = Some(ModalKind::ConfirmDiscard);
                } else {
                    self.open_path(&path);
                }
            }
            Action::Save => {
                let path = self.modal_path.clone();
                self.save_path(&path);
                if !self.dirty && self.pending_action.is_some() {
                    self.run_pending_action(ctx);
                }
            }
            Action::New(kind) => {
                if self.dirty {
                    self.pending_action = Some(PendingAction::New(kind));
                    self.modal = Some(ModalKind::ConfirmDiscard);
                } else {
                    let pattern = create_pattern(kind, None);
                    self.pattern_path = None;
                    self.modal = None;
                    self.replace_pattern(pattern, !self.headless);
                    self.view.initialized = false;
                }
            }
            Action::AddSewing => self.add_sewing_from_form(),
            Action::ExportObj => {
                let path = self.modal_path.clone();
                self.export_from_dialog(&path);
            }
            Action::AddTack => self.add_tack_from_form(),
            Action::AddPleat => self.add_pleat_from_form(),
            Action::LibraryOpen(name) => self.open_from_library(&name),
            Action::LibraryRemove(name) => self.remove_from_library_in_app(&name),
            Action::LibrarySave | Action::SaveToLibrary => self.save_to_library_from_app(),
            Action::ConfirmSave => {
                if let Some(path) = self.pattern_path.clone() {
                    let path_str = path.display().to_string();
                    self.save_path(&path_str);
                    if !self.dirty {
                        self.run_pending_action(ctx);
                    }
                } else {
                    self.modal = Some(ModalKind::Save);
                    self.modal_path = format!(
                        "{}.muslin",
                        self.pattern.name.to_lowercase().replace(' ', "-")
                    );
                    self.library_name = self.pattern.name.clone();
                }
            }
            Action::ImportPattern => {
                let options = PatternImportOptions {
                    scale: self.pattern_import_scale,
                    layer: self.pattern_import_layer,
                    sew_matching_edges: self.pattern_import_sew,
                };
                match import_pattern_file(Path::new(&self.pattern_import_path), &options) {
                    Ok((pattern, report)) => {
                        self.pattern_path = None;
                        self.modal = None;
                        self.pattern_import_error = None;
                        self.replace_pattern(pattern, !self.headless);
                        self.view.initialized = false;
                        let ignored = if report.ignored_metadata.is_empty() {
                            "none".to_owned()
                        } else {
                            report.ignored_metadata.join(", ")
                        };
                        let note = format!(
                            "{} pieces, {} holes, {} grain lines, {} notches, {} seam allowance rules, {} annotations, {} seam lines, {} seams ({:.2} ms); approximations: {}; refusals: {}; ignored metadata: {}",
                            report.piece_count,
                            report.hole_count,
                            report.grainline_count,
                            report.notch_count,
                            report.seam_allowance_count,
                            report.annotation_count,
                            report.seam_count,
                            report.sewing_relation_count,
                            report.elapsed_ms,
                            if report.approximations.is_empty() { "none".to_owned() } else { report.approximations.join(" | ") },
                            if report.refusals.is_empty() { "none".to_owned() } else { report.refusals.join(" | ") },
                            ignored
                        );
                        self.pattern_import_note = Some(note.clone());
                        self.status_message = format!("Imported {}: {note}", report.format);
                    }
                    Err(err) => {
                        self.pattern_import_note = None;
                        self.pattern_import_error = Some(format!("Import failed: {err}"));
                    }
                }
            }
            Action::OpenRunLink => {
                let link = self.modal_path.clone();
                match self.open_run_link(&link) {
                    Ok(_) => {}
                    Err(err) => self.run_link_error = Some(err),
                }
            }
            Action::CopyRunLink => match self.encode_current_run_link() {
                Ok(link) => {
                    ctx.copy_text(link.clone());
                    self.modal_path = link.clone();
                    self.run_link_error = None;
                    let entry = crate::share_links::history_entry(
                        "run",
                        &link,
                        false,
                        "",
                        "",
                        &self.pattern.name,
                        link.len(),
                        "desktop v3p run link",
                    );
                    match crate::share_links::add_history(entry) {
                        Ok(list) => {
                            self.share_history = list;
                            self.share_history_msg = format!(
                                "Added the long link ({} characters) to history.",
                                link.len()
                            );
                        }
                        Err(err) => self.share_history_msg = format!("History not saved: {err}"),
                    }
                    self.status_message = format!(
                        "Copied run link ({} characters) for the current pattern, settings, body and avatar.",
                        link.len()
                    );
                }
                Err(err) => self.run_link_error = Some(err),
            },
            Action::SaveShareBase => match crate::share_links::save_share_base(&self.share_base) {
                Ok(saved) => {
                    self.share_base = saved.clone();
                    self.share_short_msg = if saved.is_empty() {
                        "Short-link server base URL cleared: the long run link is used.".to_owned()
                    } else {
                        format!("Saved short-link server base URL {saved}.")
                    };
                    self.status_message = self.share_short_msg.clone();
                }
                Err(err) => self.share_short_msg = format!("Base URL not saved: {err}"),
            },
            Action::CreateShortLink => {
                let base = self.share_base.trim().to_owned();
                match self.encode_current_run_link() {
                    Ok(link) => {
                        if base.is_empty() {
                            self.share_short_msg = format!(
                                "No short-link server base URL configured: the long run link ({} characters) is ready and copied with Copy current run link (offline fallback). Nothing was sent.",
                                link.len()
                            );
                        } else if let Err(err) = crate::share_links::save_share_base(&base) {
                            self.share_short_msg = format!("Base URL not saved: {err}");
                        } else {
                            match crate::share_links::create_short_link(&base, &link) {
                                Ok(res) => {
                                    ctx.copy_text(res.url.clone());
                                    self.share_short_url = res.url.clone();
                                    let entry = crate::share_links::history_entry(
                                        "run",
                                        &res.url,
                                        true,
                                        &base,
                                        &res.id,
                                        &self.pattern.name,
                                        link.len(),
                                        "desktop v3p payload",
                                    );
                                    match crate::share_links::add_history(entry) {
                                        Ok(list) => self.share_history = list,
                                        Err(err) => {
                                            self.share_history_msg =
                                                format!("History not saved: {err}");
                                        }
                                    }
                                    self.share_short_msg = format!(
                                        "Created short link {} ({} characters) for the {}-character run link; copied to the clipboard. The long link above is still the offline fallback.",
                                        res.url,
                                        res.url.chars().count(),
                                        link.len()
                                    );
                                }
                                Err(err) => {
                                    self.share_short_msg = format!(
                                        "Short link not created: {err}. Fallback: the long run link ({} characters) still works offline.",
                                        link.len()
                                    );
                                }
                            }
                        }
                        self.status_message = self.share_short_msg.clone();
                    }
                    Err(err) => self.share_short_msg = format!("No run link yet: {err}"),
                }
            }
            Action::CopyShortLink => {
                if !self.share_short_url.is_empty() {
                    ctx.copy_text(self.share_short_url.clone());
                    self.share_short_msg = format!(
                        "Copied short link {} ({} characters).",
                        self.share_short_url,
                        self.share_short_url.chars().count()
                    );
                    self.status_message = self.share_short_msg.clone();
                }
            }
            Action::ReopenShareHistory(index) => {
                if let Some(entry) = self.share_history.get(index).cloned() {
                    match self.open_run_link(&entry.url) {
                        Ok(_) => {
                            let kind_word = if entry.short { "short" } else { "long" };
                            self.share_history_msg = format!(
                                "Reopened {kind_word} {} link from history ({} characters).",
                                if entry.kind.is_empty() {
                                    "run"
                                } else {
                                    entry.kind.as_str()
                                },
                                entry.url.chars().count()
                            );
                        }
                        Err(err) => {
                            self.share_history_msg = format!("Not reopened: {err}");
                            self.run_link_error = Some(err);
                        }
                    }
                } else {
                    self.share_history_msg = "That history entry is gone.".to_owned();
                }
            }
            Action::ClearShareHistory => match crate::share_links::clear_history() {
                Ok(()) => {
                    self.share_history.clear();
                    self.share_history_msg = "History cleared.".to_owned();
                    self.status_message = self.share_history_msg.clone();
                }
                Err(err) => self.share_history_msg = format!("History not cleared: {err}"),
            },
            Action::ConfirmDiscard => self.run_pending_action(ctx),
            Action::ConfirmCancel => {
                self.pending_action = None;
                self.modal = None;
            }
        }
    }

    fn draw_top_bar(&mut self, ui: &mut egui::Ui, _central_width: f32) {
        egui::Panel::top("muslin-top")
            .exact_size(top_bar_height())
            .frame(
                egui::Frame::new()
                    .fill(surface())
                    .inner_margin(egui::Margin::symmetric(12, 0)),
            )
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), top_bar_height()),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        // Left: brand and the small document actions.
                        let (mark_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                        draw_mark(ui.painter(), mark_rect.center(), 10.0);
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("Muslin")
                                .size(TEXT_BODY_LARGE)
                                .strong()
                                .color(text()),
                        );
                        pill(ui, &format!("v{}", env!("CARGO_PKG_VERSION")), muted());
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(4.0);
                        if icon_button(ui, "file-plus", "New pattern", false, true).clicked() {
                            self.modal = Some(ModalKind::New);
                        }
                        if icon_button(ui, "folder-open", "Open pattern", false, true).clicked() {
                            self.modal = Some(ModalKind::Open);
                            self.modal_path = "examples/tshirt.muslin".to_owned();
                        }
                        if icon_button(ui, "save", "Save pattern (Save As)", false, true).clicked()
                        {
                            self.modal = Some(ModalKind::Save);
                            self.modal_path = self
                                .pattern_path
                                .as_ref()
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|| "examples/tshirt.muslin".to_owned());
                            self.library_name = self.pattern.name.clone();
                        }
                        if icon_button(ui, "upload", "Import SVG or DXF pattern", false, true)
                            .clicked()
                        {
                            self.modal = Some(ModalKind::ImportPattern);
                            self.pattern_import_error = None;
                        }
                        if icon_button(ui, "library", "Pattern library", false, true).clicked() {
                            self.library_dir = default_library_dir();
                            self.library_name = self.pattern.name.clone();
                            self.refresh_library();
                            self.modal = Some(ModalKind::Library);
                        }
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(4.0);
                        if icon_button(ui, "undo-2", "Undo (Ctrl+Z)", false, self.history_index > 0)
                            .clicked()
                        {
                            self.undo();
                        }
                        if icon_button(
                            ui,
                            "redo-2",
                            "Redo (Ctrl+Shift+Z)",
                            false,
                            self.history_index + 1 < self.history.len(),
                        )
                        .clicked()
                        {
                            self.redo();
                        }

                        // Title block: document name, tab chip and state badges.
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&self.pattern.name)
                                        .size(TEXT_BODY_MEDIUM)
                                        .strong()
                                        .color(text()),
                                );
                                chip(ui, "pen-line", view_mode_tab(self.mode));
                                if self.dirty {
                                    pill(ui, "unsaved", warning());
                                } else if self.pattern_path.is_some() {
                                    pill(ui, "saved", success());
                                }
                                if self.design_draft.is_some() {
                                    pill(ui, "DESIGN DRAFT", warning());
                                }
                            });
                            ui.label(
                                RichText::new(format!(
                                    "{} piece(s) · {} · {:.0}% zoom",
                                    self.pattern.pieces.len(),
                                    self.settings.fabric.label(),
                                    self.view.zoom * 100.0
                                ))
                                .size(TEXT_CAPTION)
                                .color(muted()),
                            );
                        });

                        // Right: status badge, Simulate, scheme field, view segmented control.
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            match self.sim_status {
                                SimStatus::Running => {
                                    pill(ui, "SIMULATING", warning());
                                }
                                SimStatus::Done if self.sim_stale => {
                                    pill(ui, "NEEDS RE-RUN", warning());
                                }
                                SimStatus::Done => {
                                    pill(ui, "SIMULATED", success());
                                }
                                SimStatus::Error => {
                                    pill(ui, "ERROR", danger());
                                }
                                SimStatus::Idle => {
                                    pill(ui, "NOT SIMULATED", muted());
                                }
                            }
                            let running = self.sim_running();
                            if action_button(
                                ui,
                                if running { "rotate-3d" } else { "play" },
                                if running { "Simulating" } else { "Simulate" },
                                true,
                                !running,
                            )
                            .clicked()
                            {
                                self.start_simulation();
                            }
                            ui.add_space(4.0);
                            let scheme_label = format!("Scheme: {}", self.theme_mode.label());
                            let scheme_tip = self.theme_mode.hint();
                            if action_button(ui, "gear", &scheme_label, false, true)
                                .on_hover_text(scheme_tip)
                                .clicked()
                            {
                                self.theme_mode = match self.theme_mode {
                                    ThemeMode::System => ThemeMode::Dark,
                                    ThemeMode::Dark => ThemeMode::Light,
                                    ThemeMode::Light => ThemeMode::System,
                                };
                                save_theme_preference(self.theme_mode);
                                crate::spectrum::apply(ui.ctx(), self.theme_mode);
                            }
                            ui.add_space(4.0);
                            let view_options = [
                                (ViewMode::Studio, "Studio"),
                                (ViewMode::Ai, "AI Studio"),
                                (ViewMode::View2d, "2D"),
                                (ViewMode::View3d, "3D"),
                            ];
                            if let Some(mode) = segmented(ui, &view_options, self.mode) {
                                self.mode = mode;
                                self.ai_preview_dirty = true;
                                self.viewport_dirty = true;
                            }
                        });
                    },
                );
                let panel = ui.max_rect();
                ui.painter().hline(
                    panel.x_range(),
                    panel.bottom() - 0.5,
                    Stroke::new(BORDER_DEFAULT, line()),
                );
            });
    }

    fn draw_status_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("muslin-status")
            .exact_size(bottom_bar_height())
            .frame(
                egui::Frame::new()
                    .fill(bg())
                    .inner_margin(egui::Margin::symmetric(16, 0)),
            )
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), bottom_bar_height()),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        let adapter = if self.viewport_adapter.is_empty() {
                            "wgpu viewport"
                        } else {
                            self.viewport_adapter.as_str()
                        };
                        ui.label(RichText::new(adapter).size(TEXT_CAPTION).color(faint()));
                        ui.add_space(12.0);
                        let error_count = self
                            .validation_issues
                            .iter()
                            .chain(self.validation_issue.iter())
                            .count();
                        ui.label(
                            RichText::new(format!("{error_count} validation error(s)"))
                                .size(TEXT_CAPTION)
                                .color(if error_count > 0 { danger() } else { faint() }),
                        );
                        ui.add_space(12.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(self.tool.hint())
                                    .size(TEXT_CAPTION)
                                    .color(faint()),
                            )
                            .truncate(),
                        );
                        ui.add_space(12.0);
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&self.status_message)
                                        .size(TEXT_CAPTION)
                                        .color(muted()),
                                )
                                .truncate(),
                            );
                        });
                    },
                );
                let panel = ui.max_rect();
                ui.painter().hline(
                    panel.x_range(),
                    panel.top() + 0.5,
                    Stroke::new(1.0_f32, line()),
                );
            });
    }

    fn draw_rail(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("muslin-rail")
            .exact_size(rail_width())
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(surface())
                    .inner_margin(egui::Margin::symmetric(8, 10)),
            )
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    // Tool group.
                    let tools = [
                        Tool::Select,
                        Tool::Pan,
                        Tool::AddPoint,
                        Tool::RemovePoint,
                        Tool::Seam,
                        Tool::InternalLine,
                        Tool::Dart,
                        Tool::Grainline,
                    ];
                    for tool in tools {
                        let active = self.tool == tool;
                        if icon_button(ui, tool.icon(), tool.label(), active, true).clicked() {
                            self.tool = tool;
                            self.drag_point = None;
                            self.line_drag_start = None;
                            self.line_drag_preview = None;
                        }
                        ui.add_space(2.0);
                    }
                    // Plus button: add a rectangle panel to the pattern.
                    ui.add_space(4.0);
                    if icon_button(ui, "plus", "Add rectangle panel", false, true).clicked() {
                        self.add_panel_quick();
                    }
                    // Lower group: zoom and fit.
                    ui.add_space(6.0);
                    if icon_button(ui, "zoom-in", "Zoom in", false, true).clicked() {
                        self.view.zoom = (self.view.zoom * 1.2).clamp(0.05, 8.0);
                    }
                    if icon_button(ui, "zoom-out", "Zoom out", false, true).clicked() {
                        self.view.zoom = (self.view.zoom / 1.2).clamp(0.05, 8.0);
                    }
                    if icon_button(ui, "maximize-2", "Fit pattern", false, true).clicked() {
                        self.view.initialized = false;
                    }
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(8.0);
                    // View icons: 2D pattern view and 3D drape view.
                    if icon_button(
                        ui,
                        "table",
                        "2D pattern view",
                        self.mode == ViewMode::View2d,
                        true,
                    )
                    .clicked()
                    {
                        self.mode = if self.mode == ViewMode::View2d {
                            ViewMode::Studio
                        } else {
                            ViewMode::View2d
                        };
                    }
                    if icon_button(
                        ui,
                        "rotate-3d",
                        "3D drape view",
                        self.mode == ViewMode::View3d,
                        true,
                    )
                    .clicked()
                    {
                        self.mode = if self.mode == ViewMode::View3d {
                            ViewMode::Studio
                        } else {
                            ViewMode::View3d
                        };
                        self.viewport_dirty = true;
                    }
                    ui.add_space(3.0);
                    if icon_button(
                        ui,
                        "sparkles",
                        "AI Studio offline workflow",
                        self.mode == ViewMode::Ai,
                        true,
                    )
                    .clicked()
                    {
                        self.mode = if self.mode == ViewMode::Ai {
                            ViewMode::Studio
                        } else {
                            ViewMode::Ai
                        };
                        self.ai_preview_dirty = true;
                        self.viewport_dirty = true;
                    }

                    // Bottom group: expand and grid (snap).
                    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                        let snap_tip = if self.snap_enabled {
                            "Snap to 5 mm grid: on (N)"
                        } else {
                            "Snap to 5 mm grid: off (N)"
                        };
                        if icon_button(ui, "table", snap_tip, self.snap_enabled, true).clicked() {
                            self.snap_enabled = !self.snap_enabled;
                            self.status_message = if self.snap_enabled {
                                "Snap on: points and lines snap to 5 mm.".to_owned()
                            } else {
                                "Snap off: free placement.".to_owned()
                            };
                        }
                        ui.add_space(2.0);
                        if icon_button(
                            ui,
                            "screen-full",
                            "Expand the 3D viewport",
                            self.mode == ViewMode::View3d,
                            true,
                        )
                        .clicked()
                        {
                            self.mode = if self.mode == ViewMode::View3d {
                                ViewMode::Studio
                            } else {
                                ViewMode::View3d
                            };
                            self.viewport_dirty = true;
                        }
                    });
                });
                let panel = ui.max_rect();
                ui.painter().vline(
                    panel.right() - 0.5,
                    panel.y_range(),
                    Stroke::new(BORDER_DEFAULT, line()),
                );
            });
    }

    fn draw_inspector(&mut self, ui: &mut egui::Ui) {
        egui::Panel::right("muslin-inspector")
            .exact_size(inspector_width())
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(surface())
                    .inner_margin(egui::Margin::symmetric(SPACE_MD as i8, SPACE_MD as i8)),
            )
            .show(ui, |ui| {
                let content_w = ui.available_width().max(100.0);
                // Fixed-height header from the density tokens: title, subtitle, quick
                // actions and the search field never scroll. Only the list below scrolls.
                let header_h = inspector_header_height();
                let header_top = ui.cursor().top();
                ui.allocate_ui_with_layout(
                    Vec2::new(content_w, header_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(content_w);
                        // Header block: square icon tile, title, context badge and subtitle.
                        ui.horizontal(|ui| {
                            let (tile, _) =
                                ui.allocate_exact_size(Vec2::splat(SPACE_XL), Sense::hover());
                            ui.painter().rect_filled(
                                tile,
                                CornerRadius::same(RADIUS_SMALL as u8),
                                alpha(info(), 30),
                            );
                            draw_icon(ui.painter(), tile.shrink(SPACE_XS), "settings", info(), 1.5);
                            ui.label(
                                RichText::new("Inspector")
                                    .size(TEXT_BODY_LARGE)
                                    .strong()
                                    .color(text()),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                pill(ui, view_mode_tab(self.mode), info());
                            });
                        });
                        ui.label(
                            RichText::new(format!(
                                "{} · {}",
                                self.pattern.name,
                                self.settings.fabric.label()
                            ))
                            .size(TEXT_CAPTION)
                            .color(muted()),
                        );
                        ui.add_space(SPACE_SM);
                        // Row of small icon buttons.
                        ui.horizontal(|ui| {
                            if icon_button(
                                ui,
                                "undo-2",
                                "Undo (Ctrl+Z)",
                                false,
                                self.history_index > 0,
                            )
                            .clicked()
                            {
                                self.undo();
                            }
                            if icon_button(
                                ui,
                                "redo-2",
                                "Redo (Ctrl+Shift+Z)",
                                false,
                                self.history_index + 1 < self.history.len(),
                            )
                            .clicked()
                            {
                                self.redo();
                            }
                            if icon_button(ui, "maximize-2", "Fit pattern", false, true).clicked() {
                                self.view.initialized = false;
                            }
                            if icon_button(ui, "rotate-ccw", "Reset camera", false, true).clicked()
                            {
                                self.camera = Camera::default();
                                self.viewport_dirty = true;
                            }
                            if icon_button(
                                ui,
                                "magnet",
                                "Snap to 5 mm grid",
                                self.snap_enabled,
                                true,
                            )
                            .clicked()
                            {
                                self.snap_enabled = !self.snap_enabled;
                            }
                        });
                        ui.add_space(SPACE_XS);
                        // Long field: filter pieces and jump to controls.
                        ui.add(
                            egui::TextEdit::singleline(&mut self.inspector_search)
                                .hint_text("Search pieces and controls")
                                .desired_width(content_w)
                                .font(FontId::new(TEXT_BODY_MEDIUM, FontFamily::Proportional)),
                        );
                    },
                );
                // Opaque separator: the scrolling list is clipped to the area below it.
                let header_bottom = header_top + header_h + SPACE_XS;
                ui.painter().hline(
                    ui.max_rect().x_range(),
                    header_bottom,
                    Stroke::new(BORDER_DEFAULT, line()),
                );
                ui.add_space(SPACE_XS);
                let mut area = egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(ui.available_height().max(0.0));
                if self.headless_scroll_offset > 0.0 {
                    area = area.vertical_scroll_offset(self.headless_scroll_offset);
                }
                area.show(ui, |ui| {
                    ui.set_width(content_w);
                    ui.set_max_width(content_w);
                    if self.mode == ViewMode::Ai {
                        self.draw_ai_inspector(ui);
                    } else {
                        self.inspector_contents(ui);
                    }
                });
                let panel = ui.max_rect();
                ui.painter().vline(
                    panel.left() + 0.5,
                    panel.y_range(),
                    Stroke::new(BORDER_DEFAULT, line()),
                );
            });
    }

    fn default_trim_form(pattern: &Pattern) -> TrimForm {
        let piece = pattern
            .pieces
            .first()
            .map(|piece| piece.id.clone())
            .unwrap_or_default();
        let edge = pattern
            .pieces
            .first()
            .and_then(|piece| {
                piece
                    .seam_lines
                    .first()
                    .map(|line| line.id.clone())
                    .or_else(|| piece.internal_lines.first().map(|line| line.id.clone()))
            })
            .unwrap_or_default();
        TrimForm {
            kind: TrimKind::Button,
            piece,
            line_edge: false,
            edge,
            name: String::new(),
            spacing: 60.0,
            size: 18.0,
            offset: 0.0,
            start: 0.0,
            material: FabricKind::CottonPoplin,
            hole_x: 0.0,
            hole_y: 100.0,
            hole_angle: 0.0,
            hole_length: 22.0,
        }
    }

    fn trim_kind_icon(kind: TrimKind) -> &'static str {
        match kind {
            TrimKind::Button => "circle-dot",
            TrimKind::Zipper => "move",
            TrimKind::Piping => "spline",
        }
    }

    fn block_kind_label(kind: BlockKind) -> &'static str {
        match kind {
            BlockKind::Bodice => "Bodice",
            BlockKind::Sleeve => "Sleeve",
            BlockKind::Skirt => "Skirt",
        }
    }

    fn block_size_card(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::new(42.0, 28.0), Sense::click());
        let fill = if selected { surface_3() } else { surface() };
        let stroke_color = if selected { brand() } else { line() };
        ui.painter().rect_filled(rect, CornerRadius::same(5), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(5),
            Stroke::new(1.0_f32, stroke_color),
            StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::new(12.0, FontFamily::Proportional),
            if selected { brand() } else { text() },
        );
        response
    }

    fn trim_panel(&mut self, ui: &mut Ui) {
        section_label(ui, "Trim");
        let pieces: Vec<String> = self
            .pattern
            .pieces
            .iter()
            .map(|piece| piece.id.clone())
            .collect();
        let piece_id = self.trim_form.piece.clone();
        let (seams, lines): EdgeChoices = self
            .pattern
            .pieces
            .iter()
            .find(|piece| piece.id == piece_id)
            .map(|piece| {
                (
                    piece
                        .seam_lines
                        .iter()
                        .map(|seam| (seam.id.clone(), seam.name.clone()))
                        .collect(),
                    piece
                        .internal_lines
                        .iter()
                        .map(|line| (line.id.clone(), line.name.clone()))
                        .collect(),
                )
            })
            .unwrap_or_default();
        let choices = if self.trim_form.line_edge {
            &lines
        } else {
            &seams
        };
        if !choices.iter().any(|(id, _)| id == &self.trim_form.edge) {
            self.trim_form.edge = choices
                .first()
                .map(|(id, _)| id.clone())
                .unwrap_or_default();
        }
        let mut add_requested = false;
        let mut remove_id: Option<String> = None;
        let mut move_offset: Option<(String, f64)> = None;
        let trims = self.pattern.trims.clone();
        let holes = self.pattern.buttonholes.clone();
        let mut add_hole_requested = false;
        let mut remove_hole_id: Option<String> = None;
        let mut fasten_action: Option<(String, Option<String>, bool)> = None;
        let mut zipper_change: Option<(String, f64)> = None;
        let trim_content_w = (inspector_width() - 58.0).max(140.0);
        let trim_frame = egui::Frame::new()
            .fill(surface_2())
            .stroke(Stroke::new(1.0_f32, line()))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(8, 7))
            .show(ui, |ui| {
                ui.set_width(trim_content_w);
                ui.set_max_width(trim_content_w);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.spacing_mut().button_padding.x = 6.0;
                ui.horizontal(|ui| {
                    draw_icon(
                        ui.painter(),
                        Rect::from_min_size(ui.cursor().min, Vec2::splat(14.0)),
                        "pin",
                        faint(),
                        1.5,
                    );
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new("Trim and hardware")
                            .size(TEXT_CAPTION)
                            .color(muted()),
                    );
                });
                let kind_options = [
                    (TrimKind::Button, "Button"),
                    (TrimKind::Zipper, "Zipper"),
                    (TrimKind::Piping, "Piping"),
                ];
                if let Some(kind) = segmented(ui, &kind_options, self.trim_form.kind) {
                    self.trim_form.kind = kind;
                }
                ui.label(RichText::new("Piece").size(TEXT_MICRO).color(faint()));
                egui::ComboBox::from_id_salt("trim-piece")
                    .selected_text(if self.trim_form.piece.is_empty() {
                        "No piece"
                    } else {
                        self.trim_form.piece.as_str()
                    })
                    .width(trim_content_w)
                    .show_ui(ui, |ui| {
                        for id in &pieces {
                            if ui
                                .selectable_value(&mut self.trim_form.piece, id.clone(), id)
                                .changed()
                            {
                                self.trim_form.edge.clear();
                            }
                        }
                    });
                ui.label(RichText::new("Edge").size(TEXT_MICRO).color(faint()));
                let edge = if self.trim_form.line_edge {
                    "Internal line"
                } else {
                    "Seam line"
                };
                egui::ComboBox::from_id_salt("trim-edge-kind")
                    .selected_text(edge)
                    .width(trim_content_w)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_value(&mut self.trim_form.line_edge, false, "Seam line")
                            .changed()
                        {
                            self.trim_form.edge.clear();
                        }
                        if ui
                            .selectable_value(&mut self.trim_form.line_edge, true, "Internal line")
                            .changed()
                        {
                            self.trim_form.edge.clear();
                        }
                    });
                if choices.is_empty() {
                    ui.label(
                        RichText::new("No edges on this piece.")
                            .size(TEXT_CAPTION)
                            .color(faint()),
                    );
                } else {
                    let selected_name = choices
                        .iter()
                        .find(|(id, _)| id == &self.trim_form.edge)
                        .map(|(id, name)| format!("{id} · {name}"))
                        .unwrap_or_else(|| self.trim_form.edge.clone());
                    egui::ComboBox::from_id_salt("trim-edge")
                        .selected_text(selected_name)
                        .width(trim_content_w)
                        .show_ui(ui, |ui| {
                            for (id, name) in choices {
                                ui.selectable_value(
                                    &mut self.trim_form.edge,
                                    id.clone(),
                                    format!("{id} · {name}"),
                                );
                            }
                        });
                }
                ui.label(RichText::new("Name").size(TEXT_MICRO).color(faint()));
                ui.add(
                    egui::TextEdit::singleline(&mut self.trim_form.name)
                        .desired_width(trim_content_w)
                        .hint_text("Optional display name"),
                );
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Spacing").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::DragValue::new(&mut self.trim_form.spacing)
                                .range(0.5..=1000.0)
                                .speed(1)
                                .suffix(" mm"),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Size").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::DragValue::new(&mut self.trim_form.size)
                                .range(0.5..=200.0)
                                .speed(0.5)
                                .suffix(" mm"),
                        );
                    });
                });
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Offset").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::DragValue::new(&mut self.trim_form.offset)
                                .range(-200.0..=200.0)
                                .speed(0.5)
                                .suffix(" mm"),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Start").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::DragValue::new(&mut self.trim_form.start)
                                .range(0.0..=5000.0)
                                .speed(1)
                                .suffix(" mm"),
                        );
                    });
                });
                ui.label(RichText::new("Material").size(TEXT_MICRO).color(faint()));
                egui::ComboBox::from_id_salt("trim-material")
                    .selected_text(self.trim_form.material.label())
                    .width(trim_content_w)
                    .show_ui(ui, |ui| {
                        for kind in FabricKind::ALL {
                            ui.selectable_value(&mut self.trim_form.material, kind, kind.label());
                        }
                    });
                ui.add_space(2.0);
                if action_button(
                    ui,
                    "plus",
                    "Add trim",
                    true,
                    !pieces.is_empty() && !self.trim_form.edge.is_empty(),
                )
                .clicked()
                {
                    add_requested = true;
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    draw_icon(
                        ui.painter(),
                        Rect::from_min_size(ui.cursor().min, Vec2::splat(14.0)),
                        "circle-dot",
                        faint(),
                        1.5,
                    );
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new("Buttonholes")
                            .size(TEXT_CAPTION)
                            .color(muted()),
                    );
                });
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("X").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::DragValue::new(&mut self.trim_form.hole_x)
                                .range(-5000.0..=5000.0)
                                .speed(1.0)
                                .suffix(" mm"),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Y").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::DragValue::new(&mut self.trim_form.hole_y)
                                .range(-5000.0..=5000.0)
                                .speed(1.0)
                                .suffix(" mm"),
                        );
                    });
                });
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Angle").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::DragValue::new(&mut self.trim_form.hole_angle)
                                .range(-180.0..=180.0)
                                .speed(1.0)
                                .suffix(" deg"),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Length").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::DragValue::new(&mut self.trim_form.hole_length)
                                .range(2.0..=100.0)
                                .speed(0.5)
                                .suffix(" mm"),
                        );
                    });
                });
                if action_button(ui, "plus", "Add buttonhole", false, !pieces.is_empty()).clicked()
                {
                    add_hole_requested = true;
                }
                for trim in trims.iter().filter(|trim| trim.kind == TrimKind::Zipper) {
                    let tooth_state = self
                        .result
                        .as_ref()
                        .and_then(|result| result.trims.iter().find(|item| item.id == trim.id))
                        .map(|item| {
                            let open_count = item.teeth.iter().filter(|tooth| tooth.open).count();
                            format!(
                                "{} of {} teeth open, {} rigid bodies",
                                open_count,
                                item.teeth.len(),
                                item.bodies.len()
                            )
                        });
                    ui.label(
                        RichText::new(format!("{} open {:.2}", trim.name, trim.open_fraction))
                            .size(TEXT_MICRO)
                            .color(faint()),
                    );
                    let mut open = trim.open_fraction;
                    if ui
                        .add(egui::Slider::new(&mut open, 0.0..=1.0).show_value(false))
                        .changed()
                    {
                        zipper_change = Some((trim.id.clone(), open));
                    }
                    if let Some(state) = tooth_state {
                        ui.label(RichText::new(state).size(TEXT_MICRO).color(faint()));
                    }
                }
                if let Some(result) = self.result.as_ref() {
                    if result.summary.trim_body_count > 0 {
                        ui.label(
                            RichText::new(format!(
                                "Rigid trim bodies: {}, contacts solved {}",
                                result.summary.trim_body_count,
                                result.summary.trim_body_collision_count
                            ))
                            .size(TEXT_MICRO)
                            .color(faint()),
                        );
                    }
                }
                if !holes.is_empty() {
                    egui::ScrollArea::vertical()
                        .id_salt("trim-holes-scroll")
                        .max_height(38.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for hole in &holes {
                                let button_trim = trims.iter().find(|trim| {
                                    trim.buttonhole.as_deref() == Some(hole.id.as_str())
                                });
                                egui::Frame::new()
                                    .fill(surface())
                                    .stroke(Stroke::new(1.0_f32, line()))
                                    .corner_radius(CornerRadius::same(5))
                                    .inner_margin(egui::Margin::symmetric(7, 4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            draw_icon(
                                                ui.painter(),
                                                Rect::from_min_size(
                                                    ui.cursor().min,
                                                    Vec2::splat(14.0),
                                                ),
                                                "circle-dot",
                                                muted(),
                                                1.5,
                                            );
                                            ui.add_space(16.0);
                                            ui.label(
                                                RichText::new(&hole.name)
                                                    .size(TEXT_CAPTION)
                                                    .color(text()),
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if icon_button(
                                                        ui,
                                                        "trash-2",
                                                        "Remove buttonhole",
                                                        false,
                                                        true,
                                                    )
                                                    .clicked()
                                                    {
                                                        remove_hole_id = Some(hole.id.clone());
                                                    }
                                                },
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            let state = match button_trim {
                                                Some(trim) if trim.fastened => {
                                                    "Fastened".to_owned()
                                                }
                                                Some(_) => "Unfastened".to_owned(),
                                                None => "No button linked".to_owned(),
                                            };
                                            ui.label(
                                                RichText::new(state)
                                                    .size(TEXT_MICRO)
                                                    .color(faint()),
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if let Some(trim) = button_trim {
                                                        let label = if trim.fastened {
                                                            "Unfasten"
                                                        } else {
                                                            "Fasten"
                                                        };
                                                        let icon = if trim.fastened {
                                                            "pin"
                                                        } else {
                                                            "check"
                                                        };
                                                        if action_button(
                                                            ui,
                                                            icon,
                                                            label,
                                                            trim.fastened,
                                                            true,
                                                        )
                                                        .clicked()
                                                        {
                                                            fasten_action = Some((
                                                                trim.id.clone(),
                                                                if trim.fastened {
                                                                    None
                                                                } else {
                                                                    Some(hole.id.clone())
                                                                },
                                                                !trim.fastened,
                                                            ));
                                                        }
                                                    }
                                                },
                                            );
                                        });
                                    });
                            }
                        });
                }
                ui.separator();
                if trims.is_empty() {
                    ui.label(
                        RichText::new("No trims yet. Pick an edge and add one.")
                            .size(TEXT_CAPTION)
                            .color(faint()),
                    );
                } else {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format!("{} trim(s) on this pattern", trims.len()))
                            .size(TEXT_MICRO)
                            .color(faint()),
                    );
                    egui::ScrollArea::vertical()
                        .id_salt("trim-list-scroll")
                        .max_height(34.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for trim in &trims {
                                let edge_id = match &trim.attachment {
                                    TrimAttachment::Seam { seam } => seam.clone(),
                                    TrimAttachment::InternalLine { line } => line.clone(),
                                };
                                egui::Frame::new()
                                    .fill(surface())
                                    .stroke(Stroke::new(1.0_f32, line()))
                                    .corner_radius(CornerRadius::same(5))
                                    .inner_margin(egui::Margin::symmetric(7, 5))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            draw_icon(
                                                ui.painter(),
                                                Rect::from_min_size(
                                                    ui.cursor().min,
                                                    Vec2::splat(14.0),
                                                ),
                                                Self::trim_kind_icon(trim.kind),
                                                muted(),
                                                1.5,
                                            );
                                            ui.add_space(18.0);
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    RichText::new(&trim.name)
                                                        .size(TEXT_CAPTION)
                                                        .color(text()),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} · {}",
                                                        trim.kind.as_str(),
                                                        edge_id
                                                    ))
                                                    .size(TEXT_MICRO)
                                                    .color(faint()),
                                                );
                                            });
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("Offset")
                                                    .size(TEXT_MICRO)
                                                    .color(faint()),
                                            );
                                            let mut offset = trim.offset_mm;
                                            if ui
                                                .add(
                                                    egui::DragValue::new(&mut offset)
                                                        .range(-200.0..=200.0)
                                                        .speed(0.5)
                                                        .suffix(" mm"),
                                                )
                                                .changed()
                                            {
                                                move_offset = Some((trim.id.clone(), offset));
                                            }
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if icon_button(
                                                        ui,
                                                        "trash-2",
                                                        "Remove trim",
                                                        false,
                                                        true,
                                                    )
                                                    .clicked()
                                                    {
                                                        remove_id = Some(trim.id.clone());
                                                    }
                                                },
                                            );
                                        });
                                    });
                            }
                        });
                }
            });
        if self.headless_ui.as_deref() == Some("trim") && self.headless_scroll_offset == 0.0 {
            self.headless_scroll_offset =
                (trim_frame.response.rect.top() - top_bar_height() - 8.0).max(0.0);
        }
        if add_hole_requested {
            let n = self.pattern.buttonholes.len() + 1;
            let hole = Buttonhole {
                id: format!("buttonhole-{n}"),
                name: format!("Buttonhole {n}"),
                piece: self.trim_form.piece.clone(),
                at: PVec2::new(self.trim_form.hole_x, self.trim_form.hole_y),
                angle_deg: self.trim_form.hole_angle,
                length_mm: self.trim_form.hole_length,
            };
            match add_buttonhole(&mut self.pattern, hole) {
                Ok(added) => self.on_pattern_edited(&format!("Added buttonhole '{}'", added.id)),
                Err(err) => self.status_message = format!("Could not add buttonhole: {err}"),
            }
        }
        if let Some(id) = remove_hole_id {
            match remove_buttonhole(&mut self.pattern, &id) {
                Ok(()) => self.on_pattern_edited(&format!("Removed buttonhole '{id}'")),
                Err(err) => self.status_message = format!("Could not remove buttonhole: {err}"),
            }
        }
        if let Some((trim_id, hole, fastened)) = fasten_action {
            match fasten_button(&mut self.pattern, &trim_id, hole.as_deref(), fastened) {
                Ok(_) => self.on_pattern_edited(&if fastened {
                    format!("Fastened button '{}'", trim_id)
                } else {
                    format!("Unfastened button '{}'", trim_id)
                }),
                Err(err) => self.status_message = format!("Could not change button: {err}"),
            }
        }
        if let Some((trim_id, open)) = zipper_change {
            match set_zipper_open(&mut self.pattern, &trim_id, open) {
                Ok(_) => {
                    self.on_pattern_edited(&format!("Set zipper '{}' open to {:.2}", trim_id, open))
                }
                Err(err) => self.status_message = format!("Could not set zipper: {err}"),
            }
        }
        if let Some((id, offset)) = move_offset {
            if let Some(mut trim) = self
                .pattern
                .trims
                .iter()
                .find(|trim| trim.id == id)
                .cloned()
            {
                trim.offset_mm = offset;
                if let Err(err) = set_trim(&mut self.pattern, trim) {
                    self.status_message = format!("Could not move trim: {err}");
                } else {
                    self.on_pattern_edited(&format!("Moved trim '{id}'"));
                }
            }
        }
        if let Some(id) = remove_id {
            match remove_trim(&mut self.pattern, &id) {
                Ok(()) => self.on_pattern_edited(&format!("Removed trim '{id}'")),
                Err(err) => self.status_message = format!("Could not remove trim: {err}"),
            }
        }
        if add_requested {
            let form = self.trim_form.clone();
            let mut index = self.pattern.trims.len() + 1;
            let id = loop {
                let candidate = format!("trim-{index}");
                if !self.pattern.trims.iter().any(|trim| trim.id == candidate) {
                    break candidate;
                }
                index += 1;
            };
            let attachment = if form.line_edge {
                TrimAttachment::InternalLine { line: form.edge }
            } else {
                TrimAttachment::Seam { seam: form.edge }
            };
            let trim = Trim {
                id: id.clone(),
                name: if form.name.trim().is_empty() {
                    id.clone()
                } else {
                    form.name.trim().to_owned()
                },
                piece: form.piece,
                kind: form.kind,
                attachment,
                spacing_mm: form.spacing,
                size_mm: form.size,
                offset_mm: form.offset,
                start_mm: form.start,
                material: form.material,
                buttonhole: None,
                fastened: true,
                open_fraction: 0.0,
            };
            match add_trim(&mut self.pattern, trim) {
                Ok(_) => {
                    self.trim_form.name.clear();
                    self.on_pattern_edited(&format!("Added trim '{id}'"));
                }
                Err(err) => self.status_message = format!("Could not add trim: {err}"),
            }
        }
    }

    fn blocks_panel(&mut self, ui: &mut Ui) {
        section_label(ui, "Blocks");
        let mut insert_requested = false;
        let mut sew_requested = false;
        let mut unsew_requested = false;
        let mut sew_seams_requested = false;
        let mut unsew_seam_id: Option<String> = None;
        let seam_choices: Vec<(String, String, String)> = self
            .pattern
            .pieces
            .iter()
            .flat_map(|piece| {
                piece.seam_lines.iter().map(|seam| {
                    (
                        piece.id.clone(),
                        seam.id.clone(),
                        format!("{} / {}", piece.id, seam.id),
                    )
                })
            })
            .collect();
        let has_seam =
            |piece: &str, seam: &str| seam_choices.iter().any(|(p, s, _)| p == piece && s == seam);
        if !seam_choices.is_empty() {
            if !has_seam(&self.sewing_form.piece_a, &self.sewing_form.seam_a) {
                self.sewing_form.piece_a = seam_choices[0].0.clone();
                self.sewing_form.seam_a = seam_choices[0].1.clone();
            }
            if !has_seam(&self.sewing_form.piece_b, &self.sewing_form.seam_b) {
                let fallback = seam_choices.get(1).unwrap_or(&seam_choices[0]);
                self.sewing_form.piece_b = fallback.0.clone();
                self.sewing_form.seam_b = fallback.1.clone();
            }
        }
        let selected_block = self
            .selected_piece
            .and_then(|index| self.pattern.pieces.get(index))
            .map(|piece| piece.id.clone());
        let block_content_w = (inspector_width() - 58.0).max(160.0);
        let block_frame = egui::Frame::new()
            .fill(surface_2())
            .stroke(Stroke::new(1.0_f32, line()))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(block_content_w);
                ui.set_max_width(block_content_w);
                ui.set_min_width(block_content_w);
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.horizontal(|ui| {
                    draw_icon(
                        ui.painter(),
                        Rect::from_min_size(ui.cursor().min, Vec2::splat(14.0)),
                        "box",
                        faint(),
                        1.5,
                    );
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new("Garment blocks")
                            .size(TEXT_CAPTION)
                            .color(muted()),
                    );
                });
                egui::ComboBox::from_id_salt("block-kind")
                    .selected_text(Self::block_kind_label(self.block_kind))
                    .width(block_content_w)
                    .show_ui(ui, |ui| {
                        for kind in BlockKind::ALL {
                            ui.selectable_value(
                                &mut self.block_kind,
                                kind,
                                Self::block_kind_label(kind),
                            );
                        }
                    });
                ui.label(
                    RichText::new("Standard size")
                        .size(TEXT_MICRO)
                        .color(faint()),
                );
                ui.horizontal(|ui| {
                    for size in BlockSize::ALL {
                        let selected = self.block_size == size;
                        if Self::block_size_card(ui, size.label(), selected).clicked() {
                            self.block_size = size;
                        }
                    }
                });
                let info = get_block(self.block_kind, self.block_size);
                let m = info.measurements;
                egui::Frame::new()
                    .fill(surface())
                    .stroke(Stroke::new(1.0_f32, line()))
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_width(232.0);
                        ui.set_max_width(232.0);
                        ui.set_min_width(232.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(info.name.clone())
                                    .size(TEXT_CAPTION)
                                    .color(text())
                                    .strong(),
                            )
                            .wrap(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(info.description)
                                    .size(TEXT_MICRO)
                                    .color(muted()),
                            )
                            .wrap(),
                        );
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "Chest {:.0} · Waist {:.0} · Hip {:.0} cm",
                                    m.chest_cm, m.waist_cm, m.hip_cm
                                ))
                                .size(TEXT_MICRO)
                                .color(faint()),
                            )
                            .wrap(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "Bodice {:.0} · Sleeve {:.0} · Skirt {:.0} mm",
                                    m.bodice_length_mm, m.sleeve_length_mm, m.skirt_length_mm
                                ))
                                .size(TEXT_MICRO)
                                .color(faint()),
                            )
                            .wrap(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "Pieces: {} · {:.0} × {:.0} mm",
                                    info.pieces.join(", "),
                                    info.width_mm,
                                    info.height_mm
                                ))
                                .size(TEXT_MICRO)
                                .color(faint()),
                            )
                            .wrap(),
                        );
                    });
                ui.add_space(2.0);
                if action_button(ui, "plus", "Insert block", true, true).clicked() {
                    insert_requested = true;
                }
                ui.horizontal(|ui| {
                    let enabled = selected_block.is_some();
                    if action_button(ui, "scissors", "Sew block", false, enabled).clicked() {
                        sew_requested = true;
                    }
                    if action_button(ui, "x", "Unsew block", false, enabled).clicked() {
                        unsew_requested = true;
                    }
                });
                let help = match &selected_block {
                    Some(id) => format!("Selected: {id}\nSew pairs its seams with the garment."),
                    None => "Select a block piece to sew or unsew.".to_owned(),
                };
                ui.label(RichText::new(help).size(TEXT_MICRO).color(faint()));
                ui.add_space(4.0);
                ui.separator();
                ui.horizontal(|ui| {
                    draw_icon(
                        ui.painter(),
                        Rect::from_min_size(ui.cursor().min, Vec2::splat(14.0)),
                        "scissors",
                        faint(),
                        1.5,
                    );
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new("Any seam to any seam")
                            .size(TEXT_CAPTION)
                            .color(muted()),
                    );
                });
                if seam_choices.is_empty() {
                    ui.label(
                        RichText::new("No seam lines on the pattern.")
                            .size(TEXT_MICRO)
                            .color(faint()),
                    );
                } else {
                    let label_for = |piece: &str, seam: &str| {
                        seam_choices
                            .iter()
                            .find(|(p, s, _)| p == piece && s == seam)
                            .map(|(_, _, label)| label.clone())
                            .unwrap_or_else(|| format!("{piece}.{seam}"))
                    };
                    ui.label(RichText::new("Seam A").size(TEXT_MICRO).color(faint()));
                    egui::ComboBox::from_id_salt("blocks-seam-a")
                        .selected_text(label_for(
                            &self.sewing_form.piece_a,
                            &self.sewing_form.seam_a,
                        ))
                        .width(block_content_w)
                        .show_ui(ui, |ui| {
                            for (piece, seam, label) in &seam_choices {
                                let selected = self.sewing_form.piece_a == *piece
                                    && self.sewing_form.seam_a == *seam;
                                if ui.selectable_label(selected, label).clicked() {
                                    self.sewing_form.piece_a = piece.clone();
                                    self.sewing_form.seam_a = seam.clone();
                                }
                            }
                        });
                    ui.label(RichText::new("Seam B").size(TEXT_MICRO).color(faint()));
                    egui::ComboBox::from_id_salt("blocks-seam-b")
                        .selected_text(label_for(
                            &self.sewing_form.piece_b,
                            &self.sewing_form.seam_b,
                        ))
                        .width(block_content_w)
                        .show_ui(ui, |ui| {
                            for (piece, seam, label) in &seam_choices {
                                let selected = self.sewing_form.piece_b == *piece
                                    && self.sewing_form.seam_b == *seam;
                                if ui.selectable_label(selected, label).clicked() {
                                    self.sewing_form.piece_b = piece.clone();
                                    self.sewing_form.seam_b = seam.clone();
                                }
                            }
                        });
                    if action_button(ui, "scissors", "Sew seams", false, true).clicked() {
                        sew_seams_requested = true;
                    }
                }
                if !self.pattern.sewing.is_empty() {
                    egui::ScrollArea::vertical()
                        .id_salt("blocks-sewing-scroll")
                        .max_height(52.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for relation in &self.pattern.sewing {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{}.{} <-> {}.{}",
                                            relation.a.piece,
                                            relation.a.seam,
                                            relation.b.piece,
                                            relation.b.seam
                                        ))
                                        .size(TEXT_MICRO)
                                        .color(faint()),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if icon_button(ui, "trash-2", "Unsew seam", false, true)
                                            .clicked()
                                        {
                                            unsew_seam_id = Some(relation.id.clone());
                                        }
                                    });
                                });
                            }
                        });
                }
            });
        if self.headless_ui.as_deref() == Some("blocks") && self.headless_scroll_offset == 0.0 {
            self.headless_scroll_offset =
                (block_frame.response.rect.top() - top_bar_height() - 8.0).max(0.0);
        }
        if sew_seams_requested {
            let form = self.sewing_form.clone();
            match sew_seams(
                &mut self.pattern,
                &form.piece_a,
                &form.seam_a,
                &form.piece_b,
                &form.seam_b,
                None,
                form.reverse_b,
            ) {
                Ok(relation) => {
                    self.on_pattern_edited(&format!(
                        "Sewed {}.{} to {}.{} ({})",
                        relation.a.piece,
                        relation.a.seam,
                        relation.b.piece,
                        relation.b.seam,
                        relation.id
                    ));
                }
                Err(err) => self.status_message = format!("Could not sew seams: {err}"),
            }
        }
        if let Some(id) = unsew_seam_id {
            match unsew_seams(&mut self.pattern, &id) {
                Ok(()) => self.on_pattern_edited(&format!("Unsewed seam relation '{id}'")),
                Err(err) => self.status_message = format!("Could not unsew seam: {err}"),
            }
        }
        if sew_requested {
            if let Some(id) = &selected_block {
                match sew_block(&mut self.pattern, id, None) {
                    Ok(created) => self.on_pattern_edited(&format!(
                        "Sewed block '{}' with {} relation(s)",
                        id,
                        created.len()
                    )),
                    Err(err) => self.status_message = format!("Could not sew block: {err}"),
                }
            }
        }
        if unsew_requested {
            if let Some(id) = &selected_block {
                match unsew_block(&mut self.pattern, id) {
                    Ok(removed) => self.on_pattern_edited(&format!(
                        "Unsewed block '{}': removed {} relation(s)",
                        id,
                        removed.len()
                    )),
                    Err(err) => self.status_message = format!("Could not unsew block: {err}"),
                }
            }
        }
        if insert_requested {
            let max_x = self
                .pattern
                .pieces
                .iter()
                .flat_map(|piece| piece.outline.segments.iter())
                .map(|segment| segment.geometry.to().x)
                .fold(f64::NEG_INFINITY, f64::max);
            let x = if max_x.is_finite() { max_x + 80.0 } else { 0.0 };
            let kind = self.block_kind;
            let size = self.block_size;
            match insert_block(&mut self.pattern, kind, size, x, 0.0, None) {
                Ok(ids) => {
                    if let Some(id) = ids.first() {
                        if let Some(index) =
                            self.pattern.pieces.iter().position(|piece| &piece.id == id)
                        {
                            self.selected_piece = Some(index);
                        }
                    }
                    self.on_pattern_edited(&format!(
                        "Inserted {} block ({})",
                        Self::block_kind_label(kind),
                        size.label()
                    ));
                }
                Err(err) => self.status_message = format!("Could not insert block: {err}"),
            }
        }
    }

    fn rig_panel(&mut self, ui: &mut Ui) {
        section_label(ui, "Rig");
        let content_w = (inspector_width() - 58.0).max(180.0);
        let rig_snapshot = self.result.as_ref().and_then(|result| result.rig.clone());
        if let Some(rig) = &rig_snapshot {
            if !rig.joints.is_empty() {
                self.rig_form.selected_joint =
                    self.rig_form.selected_joint.min(rig.joints.len() - 1);
                if self.rig_form.sync_joint != Some(self.rig_form.selected_joint) {
                    let index = self.rig_form.selected_joint;
                    let joint = &rig.joints[index];
                    self.rig_form.joint_name = joint.name.clone();
                    self.rig_form.parent = joint.parent;
                    self.rig_form.x = joint.rest_position_m[0];
                    self.rig_form.y = joint.rest_position_m[1];
                    self.rig_form.z = joint.rest_position_m[2];
                    self.rig_form.sync_joint = Some(index);
                }
            }
            if self.rig_form.selected_handle.is_empty() {
                self.rig_form.selected_handle = rig
                    .ik_handles
                    .first()
                    .map(|handle| handle.id.clone())
                    .unwrap_or_default();
            }
            if self.rig_source.is_none() {
                self.rig_source = Some(template_rig(rig));
            }
        }
        let mut action: Option<RigAction> = None;
        let mut clip_section_top: Option<f32> = None;
        let mut skin_section_top: Option<f32> = None;
        let rig_frame = egui::Frame::new()
            .fill(surface_2())
            .stroke(Stroke::new(1.0_f32, line()))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(content_w);
                ui.set_max_width(content_w);
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.horizontal(|ui| {
                    draw_icon(
                        ui.painter(),
                        Rect::from_min_size(ui.cursor().min, Vec2::splat(14.0)),
                        "move",
                        faint(),
                        1.5,
                    );
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new("Skeleton, IK and retarget")
                            .size(TEXT_CAPTION)
                            .color(muted()),
                    );
                });
                ui.label(
                    RichText::new("Open rig JSON (desktop or browser)")
                        .size(TEXT_MICRO)
                        .color(faint()),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.rig_form.rig_json_path)
                            .desired_width(142.0),
                    );
                    if action_button(ui, "check", "Open", false, true).clicked() {
                        action = Some(RigAction::OpenRigJson);
                    }
                });
                let Some(rig) = &rig_snapshot else {
                    ui.label(
                        RichText::new(
                            "Run a simulation with Rig animation enabled to edit joints and clips.",
                        )
                        .size(TEXT_CAPTION)
                        .color(faint()),
                    );
                    return;
                };
                ui.label(
                    RichText::new(format!(
                        "{} joints, {} clips, {} IK handle(s)",
                        rig.joints.len(),
                        rig.clips.len(),
                        rig.ik_handles.len()
                    ))
                    .size(TEXT_MICRO)
                    .color(faint()),
                );
                ui.label(RichText::new("Joint").size(TEXT_MICRO).color(faint()));
                let selected_label = rig
                    .joints
                    .get(self.rig_form.selected_joint)
                    .map(|joint| format!("{}: {}", self.rig_form.selected_joint, joint.name))
                    .unwrap_or_else(|| "No joint".to_owned());
                egui::ComboBox::from_id_salt("rig-joint-select")
                    .selected_text(selected_label)
                    .width(content_w)
                    .show_ui(ui, |ui| {
                        for (index, joint) in rig.joints.iter().enumerate() {
                            if ui
                                .selectable_value(
                                    &mut self.rig_form.selected_joint,
                                    index,
                                    format!("{index}: {}", joint.name),
                                )
                                .changed()
                            {
                                self.rig_form.sync_joint = None;
                            }
                        }
                    });
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Name").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.rig_form.joint_name)
                                .desired_width(142.0),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Parent").size(TEXT_MICRO).color(faint()));
                        let parent_label = self
                            .rig_form
                            .parent
                            .and_then(|parent| rig.joints.get(parent))
                            .map(|joint| joint.name.clone())
                            .unwrap_or_else(|| "Root".to_owned());
                        egui::ComboBox::from_id_salt("rig-parent-select")
                            .selected_text(parent_label)
                            .width(100.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.rig_form.parent, None, "Root");
                                for (index, joint) in rig.joints.iter().enumerate() {
                                    ui.selectable_value(
                                        &mut self.rig_form.parent,
                                        Some(index),
                                        format!("{index}: {}", joint.name),
                                    );
                                }
                            });
                    });
                });
                ui.horizontal(|ui| {
                    for (axis, value) in [
                        ("X", &mut self.rig_form.x),
                        ("Y", &mut self.rig_form.y),
                        ("Z", &mut self.rig_form.z),
                    ] {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(axis).size(TEXT_MICRO).color(faint()));
                            ui.add(
                                egui::DragValue::new(value)
                                    .range(-5.0..=5.0)
                                    .speed(0.005)
                                    .max_decimals(3),
                            );
                        });
                    }
                });
                ui.horizontal(|ui| {
                    if action_button(ui, "check", "Update joint", false, true).clicked() {
                        action = Some(RigAction::UpdateJoint);
                    }
                    if icon_button(ui, "plus", "Add joint", false, true).clicked() {
                        action = Some(RigAction::AddJoint);
                    }
                    if icon_button(ui, "trash-2", "Remove joint", false, true).clicked() {
                        action = Some(RigAction::RemoveJoint);
                    }
                });
                ui.separator();
                ui.label(RichText::new("IK handles").size(TEXT_MICRO).color(faint()));
                if rig.ik_handles.is_empty() {
                    ui.label(
                        RichText::new("No IK handles yet.")
                            .size(TEXT_MICRO)
                            .color(faint()),
                    );
                } else {
                    if !rig
                        .ik_handles
                        .iter()
                        .any(|h| h.id == self.rig_form.selected_handle)
                    {
                        self.rig_form.selected_handle = rig.ik_handles[0].id.clone();
                    }
                    egui::ComboBox::from_id_salt("rig-handle-select")
                        .selected_text(self.rig_form.selected_handle.clone())
                        .width(content_w)
                        .show_ui(ui, |ui| {
                            for handle in &rig.ik_handles {
                                ui.selectable_value(
                                    &mut self.rig_form.selected_handle,
                                    handle.id.clone(),
                                    &handle.id,
                                );
                            }
                        });
                }
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Handle").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.rig_form.handle_id)
                                .desired_width(140.0),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Target X").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::DragValue::new(&mut self.rig_form.target_x)
                                .range(-5.0..=5.0)
                                .speed(0.005)
                                .max_decimals(3),
                        );
                    });
                });
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Target Y").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::DragValue::new(&mut self.rig_form.target_y)
                                .range(-5.0..=5.0)
                                .speed(0.005)
                                .max_decimals(3),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Target Z").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::DragValue::new(&mut self.rig_form.target_z)
                                .range(-5.0..=5.0)
                                .speed(0.005)
                                .max_decimals(3),
                        );
                    });
                });
                ui.horizontal(|ui| {
                    if action_button(ui, "plus", "Add IK", false, true).clicked() {
                        action = Some(RigAction::AddIk);
                    }
                    if action_button(ui, "play", "Solve IK", false, !rig.ik_handles.is_empty())
                        .clicked()
                    {
                        action = Some(RigAction::SolveIk);
                    }
                });
                ui.label(
                    RichText::new(format!(
                        "Drag a target ring in the 3D view to move the target and solve live: X right, Y up, 0.001 m per px, X clamped to {:.1}..{:.1} m and Y to {:.1}..{:.1} m, {} iterations by default (same limits as the browser IK pad).",
                        IK_TARGET_X_MIN_M,
                        IK_TARGET_X_MAX_M,
                        IK_TARGET_Y_MIN_M,
                        IK_TARGET_Y_MAX_M,
                        IK_DEFAULT_ITERATIONS
                    ))
                    .size(TEXT_MICRO)
                    .color(faint()),
                );
                if let Some(report) = &self.ik_report {
                    ui.label(
                        RichText::new(format!(
                            "IK report: {} on {} (chain root {}, {} joints, {} iterations): end effector error {:.6} m before -> {:.6} m after solving",
                            report.handle_id,
                            report.joint,
                            report.chain_root,
                            report.chain_joints,
                            report.iterations,
                            report.before_error_m,
                            report.after_error_m
                        ))
                        .size(TEXT_MICRO)
                        .color(faint()),
                    );
                }
                ui.separator();
                ui.label(
                    RichText::new("Retarget clip")
                        .size(TEXT_MICRO)
                        .color(faint()),
                );
                let source_clips: Vec<String> = self
                    .rig_source
                    .as_ref()
                    .map(|source| source.clips.iter().map(|clip| clip.name.clone()).collect())
                    .unwrap_or_default();
                if !source_clips
                    .iter()
                    .any(|clip| clip == &self.rig_form.source_clip)
                {
                    if let Some(first) = source_clips.first() {
                        self.rig_form.source_clip = first.clone();
                    }
                }
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Source clip").size(TEXT_MICRO).color(faint()));
                        egui::ComboBox::from_id_salt("rig-source-clip")
                            .selected_text(self.rig_form.source_clip.clone())
                            .width(120.0)
                            .show_ui(ui, |ui| {
                                for clip in &source_clips {
                                    ui.selectable_value(
                                        &mut self.rig_form.source_clip,
                                        clip.clone(),
                                        clip,
                                    );
                                }
                            });
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("New clip").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.rig_form.target_clip)
                                .desired_width(112.0),
                        );
                    });
                });
                if action_button(
                    ui,
                    "rotate-ccw",
                    "Retarget",
                    false,
                    !source_clips.is_empty(),
                )
                .clicked()
                {
                    action = Some(RigAction::Retarget);
                }
                ui.separator();
                clip_section_top = Some(
                    ui.label(
                        RichText::new("Clip authoring")
                            .size(TEXT_MICRO)
                            .color(faint()),
                    )
                    .rect
                    .top(),
                );
                let clip_names: Vec<String> =
                    rig.clips.iter().map(|clip| clip.name.clone()).collect();
                if !clip_names.iter().any(|name| name == &self.rig_form.clip_name) {
                    self.rig_form.clip_name = clip_names.first().cloned().unwrap_or_default();
                }
                if self.rig_form.key_joint >= rig.joints.len() {
                    self.rig_form.key_joint = 0;
                }
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Clip").size(TEXT_MICRO).color(faint()));
                        egui::ComboBox::from_id_salt("rig-clip-author")
                            .selected_text(if self.rig_form.clip_name.is_empty() {
                                "No clips".to_owned()
                            } else {
                                self.rig_form.clip_name.clone()
                            })
                            .width(116.0)
                            .show_ui(ui, |ui| {
                                for clip in &clip_names {
                                    ui.selectable_value(
                                        &mut self.rig_form.clip_name,
                                        clip.clone(),
                                        clip,
                                    );
                                }
                            });
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("New clip name").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.rig_form.new_clip_name)
                                .desired_width(110.0),
                        );
                    });
                });
                ui.horizontal(|ui| {
                    if action_button(ui, "plus", "Create clip", false, true).clicked() {
                        action = Some(RigAction::CreateClip);
                    }
                    if action_button(
                        ui,
                        "trash-2",
                        "Delete clip",
                        false,
                        !self.rig_form.clip_name.is_empty(),
                    )
                    .clicked()
                    {
                        action = Some(RigAction::DeleteClip);
                    }
                });
                let clip_times: Vec<f64> = rig
                    .clips
                    .iter()
                    .find(|clip| clip.name == self.rig_form.clip_name)
                    .map(|clip| clip.times_s.clone())
                    .unwrap_or_default();
                if !clip_times
                    .iter()
                    .any(|time| (time - self.rig_form.delete_key_time).abs() <= 1e-9)
                {
                    self.rig_form.delete_key_time = clip_times.first().copied().unwrap_or(0.0);
                }
                if !clip_times
                    .iter()
                    .any(|time| (time - self.rig_form.easing_time).abs() <= 1e-9)
                {
                    self.rig_form.easing_time = clip_times.first().copied().unwrap_or(0.0);
                }
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Key time (s)").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::DragValue::new(&mut self.rig_form.key_time)
                                .range(0.0..=600.0)
                                .speed(0.05)
                                .max_decimals(3),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Key joint").size(TEXT_MICRO).color(faint()));
                        let key_label = rig
                            .joints
                            .get(self.rig_form.key_joint)
                            .map(|joint| format!("{}: {}", self.rig_form.key_joint, joint.name))
                            .unwrap_or_default();
                        egui::ComboBox::from_id_salt("rig-key-joint")
                            .selected_text(key_label)
                            .width(118.0)
                            .show_ui(ui, |ui| {
                                for (index, joint) in rig.joints.iter().enumerate() {
                                    ui.selectable_value(
                                        &mut self.rig_form.key_joint,
                                        index,
                                        format!("{index}: {}", joint.name),
                                    );
                                }
                            });
                    });
                });
                ui.horizontal(|ui| {
                    for (label, value) in [
                        ("Quat X", &mut self.rig_form.key_qx),
                        ("Quat Y", &mut self.rig_form.key_qy),
                        ("Quat Z", &mut self.rig_form.key_qz),
                        ("Quat W", &mut self.rig_form.key_qw),
                    ] {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(label).size(TEXT_MICRO).color(faint()));
                            ui.add(
                                egui::DragValue::new(value)
                                    .range(-1.0..=1.0)
                                    .speed(0.05)
                                    .max_decimals(4),
                            );
                        });
                    }
                });
                ui.horizontal(|ui| {
                    if action_button(ui, "check", "Set key", false, true).clicked() {
                        action = Some(RigAction::SetKey);
                    }
                    if action_button(
                        ui,
                        "trash-2",
                        "Delete key",
                        false,
                        clip_times.len() >= 2,
                    )
                    .clicked()
                    {
                        action = Some(RigAction::DeleteKey);
                    }
                });
                let clip_summary = match rig
                    .clips
                    .iter()
                    .find(|clip| clip.name == self.rig_form.clip_name)
                {
                    Some(clip) if !clip.times_s.is_empty() => format!(
                        "Keys [{}] s · easings [{}]",
                        clip.times_s
                            .iter()
                            .map(|time| format!("{time:.3}"))
                            .collect::<Vec<_>>()
                            .join(", "),
                        (0..clip.times_s.len().saturating_sub(1))
                            .map(|index| clip
                                .easings
                                .get(index)
                                .map(|easing| easing.as_str())
                                .unwrap_or("linear"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    Some(_) => "No keys in this clip yet.".to_owned(),
                    None => "No clip selected: create one first.".to_owned(),
                };
                ui.label(RichText::new(clip_summary).size(TEXT_MICRO).color(faint()));
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Delete key at (s)")
                                .size(TEXT_MICRO)
                                .color(faint()),
                        );
                        egui::ComboBox::from_id_salt("rig-delete-key-time")
                            .selected_text(format!("{:.3}", self.rig_form.delete_key_time))
                            .width(84.0)
                            .show_ui(ui, |ui| {
                                for time in &clip_times {
                                    ui.selectable_value(
                                        &mut self.rig_form.delete_key_time,
                                        *time,
                                        format!("{time:.3}"),
                                    );
                                }
                            });
                    });
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Easing key at (s)")
                                .size(TEXT_MICRO)
                                .color(faint()),
                        );
                        egui::ComboBox::from_id_salt("rig-easing-time")
                            .selected_text(format!("{:.3}", self.rig_form.easing_time))
                            .width(84.0)
                            .show_ui(ui, |ui| {
                                for time in &clip_times {
                                    ui.selectable_value(
                                        &mut self.rig_form.easing_time,
                                        *time,
                                        format!("{time:.3}"),
                                    );
                                }
                            });
                    });
                });
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Easing to next key")
                                .size(TEXT_MICRO)
                                .color(faint()),
                        );
                        let current = ClipEasing::from_name(&self.rig_form.key_easing)
                            .unwrap_or(ClipEasing::Linear);
                        egui::ComboBox::from_id_salt("rig-key-easing")
                            .selected_text(easing_label(current))
                            .width(104.0)
                            .show_ui(ui, |ui| {
                                for easing in [
                                    ClipEasing::Linear,
                                    ClipEasing::Step,
                                    ClipEasing::EaseIn,
                                    ClipEasing::EaseOut,
                                    ClipEasing::EaseInOut,
                                ] {
                                    ui.selectable_value(
                                        &mut self.rig_form.key_easing,
                                        easing.as_str().to_owned(),
                                        easing_label(easing),
                                    );
                                }
                            });
                    });
                    ui.vertical(|ui| {
                        ui.label(" ");
                        if action_button(
                            ui,
                            "check",
                            "Set easing",
                            false,
                            !clip_times.is_empty(),
                        )
                        .clicked()
                        {
                            action = Some(RigAction::SetEasing);
                        }
                    });
                });
                ui.horizontal(|ui| {
                    if action_button(ui, "download", "Export GLB", false, true).clicked() {
                        action = Some(RigAction::ExportGlb);
                    }
                    if action_button(ui, "save", "Rig JSON", false, true).clicked() {
                        action = Some(RigAction::ExportRigJson);
                    }
                });
                ui.separator();
                ui.label(
                    RichText::new("Live clip preview (before export)")
                        .size(TEXT_MICRO)
                        .color(faint()),
                );
                let preview_clips: Vec<String> =
                    rig.clips.iter().map(|clip| clip.name.clone()).collect();
                if !preview_clips
                    .iter()
                    .any(|clip| clip == &self.rig_form.preview_clip)
                {
                    if let Some(first) = preview_clips.first() {
                        self.rig_form.preview_clip = first.clone();
                    }
                }
                if preview_clips.is_empty() {
                    ui.label(
                        RichText::new("No clips yet: create or author a clip first.")
                            .size(TEXT_MICRO)
                            .color(faint()),
                    );
                } else {
                    let preview_duration = rig
                        .clips
                        .iter()
                        .find(|clip| clip.name == self.rig_form.preview_clip)
                        .and_then(|clip| clip.times_s.last().copied())
                        .unwrap_or(0.0)
                        .max(0.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Clip").size(TEXT_MICRO).color(faint()));
                            egui::ComboBox::from_id_salt("rig-preview-clip")
                                .selected_text(self.rig_form.preview_clip.clone())
                                .width(120.0)
                                .show_ui(ui, |ui| {
                                    for clip in &preview_clips {
                                        if ui
                                            .selectable_value(
                                                &mut self.rig_form.preview_clip,
                                                clip.clone(),
                                                clip,
                                            )
                                            .changed()
                                        {
                                            self.rig_form.preview_time = 0.0;
                                        }
                                    }
                                });
                        });
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Time (s)").size(TEXT_MICRO).color(faint()));
                            ui.add(
                                egui::DragValue::new(&mut self.rig_form.preview_time)
                                    .range(0.0..=preview_duration.max(0.001))
                                    .speed(0.01)
                                    .max_decimals(3),
                            );
                        });
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Speed").size(TEXT_MICRO).color(faint()));
                            egui::ComboBox::from_id_salt("rig-preview-speed")
                                .selected_text(format!("{:.1}x", self.rig_form.preview_speed))
                                .width(64.0)
                                .show_ui(ui, |ui| {
                                    for speed in [0.5_f32, 1.0, 2.0] {
                                        ui.selectable_value(
                                            &mut self.rig_form.preview_speed,
                                            speed,
                                            format!("{speed:.1}x"),
                                        );
                                    }
                                });
                        });
                    });
                    ui.horizontal(|ui| {
                        if action_button(
                            ui,
                            if self.rig_form.preview_playing {
                                "pause"
                            } else {
                                "play"
                            },
                            if self.rig_preview_enabled {
                                if self.rig_form.preview_playing {
                                    "Pause preview"
                                } else {
                                    "Resume preview"
                                }
                            } else {
                                "Preview clip"
                            },
                            false,
                            true,
                        )
                        .clicked()
                        {
                            if !self.rig_preview_enabled {
                                self.rig_preview_enabled = true;
                                self.rig_form.preview_playing = true;
                            } else {
                                self.rig_form.preview_playing =
                                    !self.rig_form.preview_playing;
                            }
                        }
                        if self.rig_preview_enabled
                            && action_button(ui, "x", "Exit preview", false, true).clicked()
                        {
                            self.rig_preview_enabled = false;
                            self.rig_preview_pose = None;
                            self.rig_form.preview_playing = false;
                            self.viewport_dirty = true;
                        }
                        ui.checkbox(
                            &mut self.rig_form.preview_show_skeleton,
                            RichText::new("Skeleton").size(TEXT_MICRO).color(muted()),
                        );
                    });
                    let status = if let Some(pose) = &self.rig_preview_pose {
                        format!(
                            "Live preview '{}' t={:.3}/{:.2} s · {} vertices · max move {:.4} m · pose {:.3} ms",
                            pose.clip,
                            pose.sampled_time_s,
                            pose.duration_s,
                            pose.vertices_m.len(),
                            pose.max_displacement_m,
                            self.rig_preview_elapsed_ms
                        )
                    } else {
                        "Press Preview clip to deform the cloth from the clip keys before export."
                            .to_owned()
                    };
                    ui.label(RichText::new(status).size(TEXT_MICRO).color(faint()));
                }
                ui.separator();
                skin_section_top = Some(
                    ui.label(
                        RichText::new("Skin weights")
                            .size(TEXT_MICRO)
                            .color(faint()),
                    )
                    .rect
                    .top(),
                );
                if !rig
                    .joints
                    .iter()
                    .any(|joint| joint.name == self.rig_form.paint_joint)
                {
                    self.rig_form.paint_joint = rig
                        .joints
                        .get(self.rig_form.selected_joint)
                        .map(|joint| joint.name.clone())
                        .unwrap_or_default();
                }
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Paint joint").size(TEXT_MICRO).color(faint()));
                        egui::ComboBox::from_id_salt("rig-paint-joint")
                            .selected_text(self.rig_form.paint_joint.clone())
                            .width(122.0)
                            .show_ui(ui, |ui| {
                                for joint in &rig.joints {
                                    ui.selectable_value(
                                        &mut self.rig_form.paint_joint,
                                        joint.name.clone(),
                                        &joint.name,
                                    );
                                }
                            });
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Falloff").size(TEXT_MICRO).color(faint()));
                        egui::ComboBox::from_id_salt("rig-paint-falloff")
                            .selected_text(falloff_label(&self.rig_form.paint_falloff))
                            .width(92.0)
                            .show_ui(ui, |ui| {
                                for name in ["smooth", "linear", "constant"] {
                                    ui.selectable_value(
                                        &mut self.rig_form.paint_falloff,
                                        name.to_owned(),
                                        falloff_label(name),
                                    );
                                }
                            });
                    });
                });
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Radius (m)").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::DragValue::new(&mut self.rig_form.paint_radius)
                                .range(0.01..=2.0)
                                .speed(0.005)
                                .max_decimals(3),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Strength").size(TEXT_MICRO).color(faint()));
                        ui.add(
                            egui::DragValue::new(&mut self.rig_form.paint_strength)
                                .range(0.0..=1.0)
                                .speed(0.01)
                                .max_decimals(2),
                        );
                    });
                });
                ui.checkbox(
                    &mut self.rig_form.paint_mode,
                    RichText::new("Paint mode (drag on the 3D cloth)")
                        .size(TEXT_MICRO)
                        .color(muted()),
                );
                ui.horizontal(|ui| {
                    if action_button(
                        ui,
                        "rotate-ccw",
                        "Undo stroke",
                        false,
                        self.rig_paint_before.is_some(),
                    )
                    .clicked()
                    {
                        action = Some(RigAction::UndoWeights);
                    }
                    if action_button(ui, "x", "Reset weights", false, true).clicked() {
                        action = Some(RigAction::ResetWeights);
                    }
                });
                let paint_status = if self.rig_form.paint_status.is_empty() {
                    "Skin weight painting: pick a joint, set radius, strength and falloff, turn on Paint mode, then drag on the 3D cloth view.".to_owned()
                } else {
                    self.rig_form.paint_status.clone()
                };
                ui.label(RichText::new(paint_status).size(TEXT_MICRO).color(faint()));
            });
        if self.rig_preview_enabled {
            let dt = ui.ctx().input(|i| i.stable_dt).min(0.1) as f64;
            if let Some(rig) = rig_snapshot.as_ref() {
                let duration = rig
                    .clips
                    .iter()
                    .find(|clip| clip.name == self.rig_form.preview_clip)
                    .and_then(|clip| clip.times_s.last().copied())
                    .unwrap_or(0.0)
                    .max(0.0);
                if self.rig_form.preview_playing && duration > 0.0 {
                    self.rig_form.preview_time += dt * self.rig_form.preview_speed.max(0.25) as f64;
                    if self.rig_form.preview_time > duration {
                        self.rig_form.preview_time %= duration;
                    }
                }
                let clip = self.rig_form.preview_clip.clone();
                let time = self.rig_form.preview_time;
                if let Some(result) = self.result.as_ref() {
                    if let Some(rig) = result.rig.as_ref() {
                        let started = std::time::Instant::now();
                        match pose_rig_clip(rig, &result.positions_m, &clip, time) {
                            Ok(pose) => {
                                self.rig_preview_elapsed_ms =
                                    started.elapsed().as_secs_f64() * 1000.0;
                                self.rig_preview_pose = Some(pose);
                                self.viewport_dirty = true;
                            }
                            Err(err) => {
                                self.status_message = format!("Live clip preview failed: {err}");
                                self.rig_preview_enabled = false;
                                self.rig_preview_pose = None;
                                self.rig_form.preview_playing = false;
                                self.viewport_dirty = true;
                            }
                        }
                    }
                }
            }
        }
        match self.headless_ui.as_deref() {
            Some("rig") | Some("rig-ik") | Some("rig-ik-drag")
                if self.headless_scroll_offset == 0.0 =>
            {
                self.headless_scroll_offset =
                    (rig_frame.response.rect.top() - top_bar_height() - 28.0).max(0.0);
            }
            Some("rig-clips") if self.headless_scroll_offset == 0.0 => {
                if let Some(top) = clip_section_top {
                    self.headless_scroll_offset = (top - top_bar_height() - 168.0).max(0.0);
                }
            }
            Some("rig-paint") if self.headless_scroll_offset == 0.0 => {
                if let Some(top) = skin_section_top {
                    self.headless_scroll_offset = (top - top_bar_height() - 168.0).max(0.0);
                }
            }
            _ => {}
        }
        let Some(action) = action else {
            return;
        };
        match action {
            RigAction::ExportGlb => {
                let base = self
                    .pattern_path
                    .clone()
                    .unwrap_or_else(|| PathBuf::from("muslin-rig"));
                let path = base.with_extension("glb");
                match self.export_to(ExportFormat::Glb, &path) {
                    Ok(message) => self.status_message = message,
                    Err(err) => self.status_message = err,
                }
            }
            RigAction::ExportRigJson => {
                let base = self
                    .pattern_path
                    .clone()
                    .unwrap_or_else(|| PathBuf::from("muslin-rig"));
                let path = base.with_extension("rig.json");
                if let Some(rig) = self.result.as_ref().and_then(|result| result.rig.as_ref()) {
                    match serde_json::to_string_pretty(rig)
                        .map_err(|err| err.to_string())
                        .and_then(|text| {
                            std::fs::write(&path, text)
                                .map(|()| path.display().to_string())
                                .map_err(|err| err.to_string())
                        }) {
                        Ok(path) => self.status_message = format!("Exported rig JSON to {path}"),
                        Err(err) => self.status_message = format!("Could not export rig: {err}"),
                    }
                }
            }
            RigAction::OpenRigJson => self.open_rig_json_from_form(),
            RigAction::UndoWeights => self.undo_rig_paint_stroke(),
            RigAction::ResetWeights => self.reset_rig_weights(),
            other => {
                let form = self.rig_form.clone();
                if let Some(result) = self.result.as_mut() {
                    match perform_rig_action(result, &form, other) {
                        Ok(message) => self.status_message = message,
                        Err(err) => self.status_message = format!("Rig edit failed: {err}"),
                    }
                    if matches!(other, RigAction::SolveIk) {
                        let solved_id = if form.selected_handle.trim().is_empty() {
                            result
                                .rig
                                .as_ref()
                                .and_then(|rig| rig.ik_handles.last().map(|h| h.id.clone()))
                                .unwrap_or_default()
                        } else {
                            form.selected_handle.clone()
                        };
                        self.ik_report = result
                            .rig
                            .as_ref()
                            .and_then(|rig| solve_ik_handle_report(rig, &solved_id).ok())
                            .map(|(_, report)| report);
                    }
                    self.rig_form.sync_joint = None;
                    if let Some(rig) = result.rig.as_ref() {
                        self.rig_form.selected_joint = self
                            .rig_form
                            .selected_joint
                            .min(rig.joints.len().saturating_sub(1));
                        if !rig
                            .ik_handles
                            .iter()
                            .any(|h| h.id == self.rig_form.selected_handle)
                        {
                            self.rig_form.selected_handle = rig
                                .ik_handles
                                .last()
                                .map(|handle| handle.id.clone())
                                .unwrap_or_default();
                        }
                    }
                }
            }
        }
    }

    fn grading_panel(&mut self, ui: &mut Ui) {
        enum GradeAction {
            Nest,
            AllSizes,
            ToSize,
            Export,
        }
        section_label(ui, "Grading");
        let content_w = (inspector_width() - 58.0).max(180.0);
        let table = measurement_table();
        let base = self.grade_base;
        let mut action: Option<GradeAction> = None;
        let frame = egui::Frame::new()
            .fill(surface_2())
            .stroke(Stroke::new(1.0_f32, line()))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(content_w);
                ui.set_max_width(content_w);
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.horizontal(|ui| {
                    draw_icon(
                        ui.painter(),
                        Rect::from_min_size(ui.cursor().min, Vec2::splat(14.0)),
                        "table",
                        faint(),
                        1.5,
                    );
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new("Size table and graded nest")
                            .size(TEXT_CAPTION)
                            .color(muted()),
                    );
                });
                let col_frac = [0.11_f32, 0.18, 0.17, 0.17, 0.19, 0.18];
                let col_text = ["Size", "Bust", "Waist", "Hip", "Shldr", "Back"];
                let table_w = ui.available_width();
                let font = FontId::new(10.5, FontFamily::Proportional);
                let mono = FontId::new(10.5, FontFamily::Monospace);
                let draw_row =
                    |ui: &mut Ui, values: &[String; 6], highlight: bool, is_header: bool| {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(table_w, 18.0), Sense::hover());
                        let painter = ui.painter();
                        if highlight {
                            painter.rect_filled(rect, CornerRadius::same(4), alpha(brand(), 26));
                        } else if is_header {
                            painter.rect_filled(rect, CornerRadius::same(4), surface_3());
                        }
                        let mut x = rect.left() + 4.0;
                        for (index, cell) in values.iter().enumerate() {
                            let w = table_w * col_frac[index];
                            let color = if is_header {
                                muted()
                            } else if index == 0 && highlight {
                                brand()
                            } else {
                                text()
                            };
                            let align = if index == 0 {
                                Align2::LEFT_CENTER
                            } else {
                                Align2::RIGHT_CENTER
                            };
                            let px = if index == 0 { x } else { x + w - 4.0 };
                            painter.text(
                                Pos2::new(px, rect.center().y),
                                align,
                                cell,
                                if is_header {
                                    font.clone()
                                } else {
                                    mono.clone()
                                },
                                color,
                            );
                            x += w;
                        }
                    };
                let header = col_text.map(str::to_owned);
                draw_row(ui, &header, false, true);
                for row in &table {
                    let values = [
                        row.label.to_owned(),
                        format!("{:.0}", row.bust_cm),
                        format!("{:.0}", row.waist_cm),
                        format!("{:.0}", row.hip_cm),
                        format!("{:.1}", row.shoulder_cm),
                        format!("{:.1}", row.back_length_cm),
                    ];
                    draw_row(ui, &values, row.size == base, false);
                }
                ui.label(
                    RichText::new("Measurements in cm: bust, waist, hip, shoulder, back length.")
                        .size(TEXT_MICRO)
                        .color(faint()),
                );
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Base size").size(TEXT_CAPTION).color(muted()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        egui::ComboBox::from_id_salt("grade-base-size")
                            .selected_text(self.grade_base.label())
                            .width(86.0)
                            .show_ui(ui, |ui| {
                                for size in GradeSize::ALL {
                                    ui.selectable_value(&mut self.grade_base, size, size.label());
                                }
                            });
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Nest gap").size(TEXT_CAPTION).color(muted()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            egui::DragValue::new(&mut self.grade_nest_spacing)
                                .range(0.0..=200.0)
                                .speed(1.0)
                                .suffix(" mm"),
                        );
                    });
                });
                if action_button(ui, "layers", "Show graded nest", false, true).clicked() {
                    action = Some(GradeAction::Nest);
                }
                if action_button(ui, "file-plus", "Grade all six sizes", false, true).clicked() {
                    action = Some(GradeAction::AllSizes);
                }
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Target size")
                            .size(TEXT_CAPTION)
                            .color(muted()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        egui::ComboBox::from_id_salt("grade-target-size")
                            .selected_text(self.grade_target.label())
                            .width(86.0)
                            .show_ui(ui, |ui| {
                                for size in GradeSize::ALL {
                                    ui.selectable_value(&mut self.grade_target, size, size.label());
                                }
                            });
                    });
                });
                if action_button(ui, "file-plus", "Grade to size", false, true).clicked() {
                    action = Some(GradeAction::ToSize);
                }
                ui.label(
                    RichText::new("Export prefix")
                        .size(TEXT_MICRO)
                        .color(faint()),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.grade_export_path)
                        .desired_width(content_w)
                        .font(FontId::new(11.0, FontFamily::Monospace)),
                );
                if action_button(ui, "download", "Export all sizes", false, true).clicked() {
                    action = Some(GradeAction::Export);
                }
                if !self.grade_status.is_empty() {
                    ui.label(
                        RichText::new(&self.grade_status)
                            .size(TEXT_MICRO)
                            .color(faint()),
                    );
                }
            });
        if self.headless_ui.as_deref() == Some("grading") && self.headless_scroll_offset == 0.0 {
            self.headless_scroll_offset =
                (frame.response.rect.top() - top_bar_height() - 28.0).max(0.0);
        }
        let base = self.grade_base;
        let target = self.grade_target;
        let spacing = self.grade_nest_spacing;
        match action {
            Some(GradeAction::Nest) => {
                if let Err(err) = self.apply_grade_nest(base, &GradeSize::ALL, spacing) {
                    self.grade_status = format!("Could not grade nest: {err}");
                }
            }
            Some(GradeAction::AllSizes) => {
                if let Err(err) = self.apply_grade_set(base, spacing) {
                    self.grade_status = format!("Could not grade all sizes: {err}");
                }
            }
            Some(GradeAction::ToSize) => {
                if let Err(err) = self.apply_grade_to_size(base, target) {
                    self.grade_status = format!("Could not grade pattern: {err}");
                }
            }
            Some(GradeAction::Export) => {
                if let Err(err) = self.export_graded_sizes(base) {
                    self.grade_status = format!("Could not export graded sizes: {err}");
                }
            }
            None => {}
        }
    }

    fn motion_panel(&mut self, ui: &mut Ui) {
        enum MotionAction {
            Import,
            Apply,
            Blend,
        }
        section_label(ui, "Motion capture");
        let content_w = (inspector_width() - 58.0).max(180.0);
        let rig_clips: Vec<String> = self
            .result
            .as_ref()
            .and_then(|result| result.rig.as_ref())
            .map(|rig| rig.clips.iter().map(|clip| clip.name.clone()).collect())
            .unwrap_or_default();
        let clip_summary = self.motion_clip.as_ref().map(|clip| {
            format!(
                "{} · {} · {} joints · {} frames · {:.0} fps · {:.2} s",
                clip.name,
                clip.source_format,
                clip.source_joint_count,
                clip.source_frame_count,
                clip.fps,
                clip.duration_s
            )
        });
        let can_apply = clip_summary.is_some() && self.result.is_some();
        let mut action: Option<MotionAction> = None;
        let frame = egui::Frame::new()
            .fill(surface_2())
            .stroke(Stroke::new(1.0_f32, line()))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(content_w);
                ui.set_max_width(content_w);
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.horizontal(|ui| {
                    draw_icon(
                        ui.painter(),
                        Rect::from_min_size(ui.cursor().min, Vec2::splat(14.0)),
                        "media",
                        faint(),
                        1.5,
                    );
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new("BVH and FBX motion clips")
                            .size(TEXT_CAPTION)
                            .color(muted()),
                    );
                });
                ui.label(RichText::new("Source file").size(TEXT_MICRO).color(faint()));
                ui.add(
                    egui::TextEdit::singleline(&mut self.motion_path)
                        .desired_width(content_w)
                        .font(FontId::new(11.0, FontFamily::Monospace)),
                );
                if action_button(ui, "upload", "Import motion", false, true).clicked() {
                    action = Some(MotionAction::Import);
                }
                if let Some(err) = &self.motion_error {
                    ui.label(RichText::new(err).size(TEXT_MICRO).color(danger()));
                }
                if let Some(summary) = &clip_summary {
                    ui.label(RichText::new(summary).size(TEXT_MICRO).color(text()));
                    ui.add_space(2.0);
                    ui.label(RichText::new("Retime (speed, start, duration, FPS)").size(TEXT_MICRO).color(faint()));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Speed").size(TEXT_CAPTION).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add(
                                egui::DragValue::new(&mut self.motion_speed)
                                    .range(0.1..=4.0)
                                    .speed(0.05)
                                    .suffix("x"),
                            );
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Start").size(TEXT_CAPTION).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add(
                                egui::DragValue::new(&mut self.motion_start_s)
                                    .range(0.0..=60.0)
                                    .speed(0.02)
                                    .suffix(" s"),
                            );
                        });
                    });
                    ui.horizontal(|ui| {
                        checkbox(ui, &mut self.motion_use_duration, "Set duration");
                        if self.motion_use_duration {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add(
                                    egui::DragValue::new(&mut self.motion_duration_s)
                                        .range(0.05..=600.0)
                                        .speed(0.05)
                                        .suffix(" s"),
                                );
                            });
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Sample FPS").size(TEXT_CAPTION).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add(
                                egui::DragValue::new(&mut self.motion_sample_fps)
                                    .range(1.0..=120.0)
                                    .speed(1.0),
                            );
                        });
                    });
                    ui.label(RichText::new("Clip name").size(TEXT_MICRO).color(faint()));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.motion_clip_name)
                            .desired_width(content_w)
                            .font(FontId::new(11.0, FontFamily::Monospace)),
                    );
                    if action_button(ui, "check", "Apply to rig", false, can_apply).clicked() {
                        action = Some(MotionAction::Apply);
                    }
                }
                ui.separator();
                ui.label(RichText::new("Rig clips and blend").size(TEXT_MICRO).color(faint()));
                if rig_clips.is_empty() {
                    ui.label(
                        RichText::new("Run a simulation with Rig animation enabled to create rig clips.")
                            .size(TEXT_MICRO)
                            .color(faint()),
                    );
                } else {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Preview").size(TEXT_CAPTION).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let label = if self.motion_selected_rig_clip.is_empty() {
                                "Simulation frames".to_owned()
                            } else {
                                self.motion_selected_rig_clip.clone()
                            };
                            egui::ComboBox::from_id_salt("motion-preview-clip")
                                .selected_text(label)
                                .width(150.0)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(
                                            self.motion_selected_rig_clip.is_empty(),
                                            "Simulation frames",
                                        )
                                        .clicked()
                                    {
                                        self.motion_selected_rig_clip.clear();
                                        self.motion_time_s = 0.0;
                                    }
                                    for clip in &rig_clips {
                                        if ui
                                            .selectable_label(
                                                self.motion_selected_rig_clip == *clip,
                                                clip,
                                            )
                                            .clicked()
                                        {
                                            self.motion_selected_rig_clip = clip.clone();
                                            self.motion_time_s = 0.0;
                                        }
                                    }
                                });
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Clip A").size(TEXT_MICRO).color(faint()));
                            egui::ComboBox::from_id_salt("motion-blend-a")
                                .selected_text(self.motion_blend_a.clone())
                                .width(116.0)
                                .show_ui(ui, |ui| {
                                    for clip in &rig_clips {
                                        ui.selectable_value(
                                            &mut self.motion_blend_a,
                                            clip.clone(),
                                            clip,
                                        );
                                    }
                                });
                        });
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Clip B").size(TEXT_MICRO).color(faint()));
                            egui::ComboBox::from_id_salt("motion-blend-b")
                                .selected_text(if self.motion_blend_b.is_empty() {
                                    "(choose)".to_owned()
                                } else {
                                    self.motion_blend_b.clone()
                                })
                                .width(116.0)
                                .show_ui(ui, |ui| {
                                    for clip in &rig_clips {
                                        ui.selectable_value(
                                            &mut self.motion_blend_b,
                                            clip.clone(),
                                            clip,
                                        );
                                    }
                                });
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Weight").size(TEXT_CAPTION).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add(
                                egui::DragValue::new(&mut self.motion_blend_weight)
                                    .range(0.0..=1.0)
                                    .speed(0.02),
                            );
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Name").size(TEXT_CAPTION).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.motion_blend_name)
                                    .desired_width(110.0)
                                    .font(FontId::new(11.0, FontFamily::Monospace)),
                            );
                        });
                    });
                    let can_blend = rig_clips.iter().any(|c| c == &self.motion_blend_a)
                        && rig_clips.iter().any(|c| c == &self.motion_blend_b);
                    if action_button(ui, "rotate-ccw", "Blend clips", false, can_blend).clicked()
                    {
                        action = Some(MotionAction::Blend);
                    }
                    ui.label(
                        RichText::new("Use the timeline play, scrub, loop and speed controls to preview the selected clip.")
                            .size(TEXT_MICRO)
                            .color(faint()),
                    );
                }
                if !self.motion_status.is_empty() {
                    ui.label(
                        RichText::new(&self.motion_status)
                            .size(TEXT_MICRO)
                            .color(faint()),
                    );
                }
            });
        if self.headless_ui.as_deref() == Some("motion-import")
            && self.headless_scroll_offset == 0.0
        {
            self.headless_scroll_offset =
                (frame.response.rect.top() - top_bar_height() - 28.0).max(0.0);
        }
        match action {
            Some(MotionAction::Import) => {
                let _ = self.load_motion_clip_from_path();
            }
            Some(MotionAction::Apply) => {
                if let Err(err) = self.apply_loaded_motion_to_rig() {
                    self.motion_status = format!("Apply failed: {err}");
                }
            }
            Some(MotionAction::Blend) => {
                if let Err(err) = self.blend_rig_clips_now() {
                    self.motion_status = format!("Blend failed: {err}");
                }
            }
            None => {}
        }
    }

    fn layer_panel(&mut self, ui: &mut Ui) {
        section_label(ui, "Layer stack");
        let content_w = (inspector_width() - 58.0).max(180.0);
        egui::Frame::new()
            .fill(surface_2())
            .stroke(Stroke::new(1.0_f32, line()))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(content_w);
                ui.set_max_width(content_w);
                ui.spacing_mut().item_spacing.y = 5.0;
                let mut changed = false;
                if self.settings.layer_settings.is_empty() {
                    ui.label(
                        RichText::new("No layers in this pattern yet.")
                            .size(TEXT_CAPTION)
                            .color(faint()),
                    );
                }
                let count = self.settings.layer_settings.len();
                for index in 0..count {
                    let layer = self.settings.layer_settings[index].layer;
                    ui.horizontal(|ui| {
                        pill(ui, &format!("L{layer}"), muted());
                        let current = self.settings.layer_settings[index]
                            .fabric
                            .unwrap_or(self.settings.fabric);
                        let mut chosen: Option<FabricKind> = None;
                        egui::ComboBox::from_id_salt(("layer-fabric-select", layer))
                            .selected_text(current.label())
                            .width(118.0)
                            .show_ui(ui, |ui| {
                                for fabric in FabricKind::ALL {
                                    if ui
                                        .selectable_label(current == fabric, fabric.label())
                                        .clicked()
                                    {
                                        chosen = Some(fabric);
                                    }
                                }
                            });
                        if let Some(fabric) = chosen {
                            self.settings.layer_settings[index].fabric = Some(fabric);
                            changed = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let before = self.settings.layer_settings[index].pressure_scale;
                            ui.add(
                                egui::DragValue::new(
                                    &mut self.settings.layer_settings[index].pressure_scale,
                                )
                                .speed(0.05)
                                .range(0.0..=2.0)
                                .suffix("x"),
                            );
                            if (before - self.settings.layer_settings[index].pressure_scale).abs()
                                > 1e-9
                            {
                                changed = true;
                            }
                        });
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Body motion")
                            .size(TEXT_CAPTION)
                            .color(muted()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let before = self.settings.body_motion;
                        egui::ComboBox::from_id_salt("body-motion-select")
                            .selected_text(self.settings.body_motion.label())
                            .width(124.0)
                            .show_ui(ui, |ui| {
                                for motion in [BodyMotion::None, BodyMotion::Walk, BodyMotion::Turn]
                                {
                                    ui.selectable_value(
                                        &mut self.settings.body_motion,
                                        motion,
                                        motion.label(),
                                    );
                                }
                            });
                        if before != self.settings.body_motion {
                            changed = true;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Cycles").size(TEXT_CAPTION).color(muted()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let before = self.settings.body_motion_cycles;
                        ui.add(
                            egui::DragValue::new(&mut self.settings.body_motion_cycles)
                                .speed(1.0)
                                .range(1..=10),
                        );
                        if before != self.settings.body_motion_cycles {
                            changed = true;
                        }
                    });
                });
                if changed {
                    self.mark_config_changed(
                        "Layer or motion settings changed. Simulate to update the drape."
                            .to_owned(),
                    );
                }
            });
    }

    fn inspector_contents(&mut self, ui: &mut Ui) {
        self.sync_layer_settings();
        let mut layer_open = self.section_layer_open;
        let layer_now = section_header(ui, "layers", "Layer stack", None, &mut layer_open);
        self.section_layer_open = layer_now;
        if layer_now {
            self.layer_panel(ui);
        }
        ui.add_space(6.0);
        let mut grading_open = self.section_grading_open;
        let grading_now = section_header(
            ui,
            "ruler",
            "Grading",
            Some("size table"),
            &mut grading_open,
        );
        self.section_grading_open = grading_now;
        if grading_now {
            self.grading_panel(ui);
        }
        ui.add_space(6.0);
        let mut design_open = self.section_design_open;
        let design_now = section_header(
            ui,
            "sparkles",
            "Design assistant",
            Some("offline"),
            &mut design_open,
        );
        self.section_design_open = design_now;
        if design_now {
            self.design_panel(ui);
        }
        ui.add_space(6.0);
        let mut pieces_open = self.section_pieces_open;
        let pieces_value = format!("{} piece(s)", self.pattern.pieces.len());
        let pieces_now = section_header(
            ui,
            "pen-line",
            "Pattern and pieces",
            Some(&pieces_value),
            &mut pieces_open,
        );
        self.section_pieces_open = pieces_now;
        if pieces_now {
            let selected_key = self
                .selected_piece
                .and_then(|index| self.pattern.pieces.get(index))
                .map(|piece| piece.id.clone());
            if self.piece_name_for != selected_key {
                self.piece_name_for = selected_key;
                self.piece_name_edit = self
                    .selected_piece
                    .and_then(|index| self.pattern.pieces.get(index))
                    .map(|piece| piece.name.clone())
                    .unwrap_or_default();
            }
            let issues: Vec<ValidationIssue> = self
                .validation_issues
                .iter()
                .chain(self.validation_issue.iter())
                .cloned()
                .collect();
            if !issues.is_empty() {
                section_label(ui, "Validation");
                let mut select: Option<(Option<String>, Option<String>)> = None;
                egui::Frame::new()
                    .fill(alpha(danger(), 26))
                    .stroke(Stroke::new(1.0_f32, danger()))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            draw_icon(
                                ui.painter(),
                                Rect::from_min_size(ui.cursor().min, Vec2::splat(14.0)),
                                "triangle-alert",
                                danger(),
                                1.5,
                            );
                            ui.add_space(18.0);
                            ui.label(
                                RichText::new(format!("{} validation error(s)", issues.len()))
                                    .size(TEXT_CAPTION)
                                    .color(danger()),
                            );
                        });
                        for issue in &issues {
                            let piece = issue.piece_id.as_deref().unwrap_or("pattern");
                            let segment = issue
                                .segment_id
                                .as_deref()
                                .map(|id| format!(" · segment {id}"))
                                .unwrap_or_default();
                            let issue_text = format!("{piece}{segment}: {}", issue.message);
                            let response = ui.add(
                                egui::Label::new(
                                    RichText::new(issue_text).size(TEXT_CAPTION).color(text()),
                                )
                                .sense(Sense::click()),
                            );
                            if response.clicked() {
                                select = Some((issue.piece_id.clone(), issue.segment_id.clone()));
                            }
                        }
                    });
                if let Some((Some(piece_id), segment_id)) = select {
                    if let Some(index) = self
                        .pattern
                        .pieces
                        .iter()
                        .position(|piece| piece.id == piece_id)
                    {
                        self.selected_piece = Some(index);
                        self.selected_vertex = segment_id.map(|segment| VertexSel {
                            piece: index,
                            segment: Some(segment),
                            field: PointField::To,
                        });
                        self.selected_sewing = None;
                    }
                }
                ui.add_space(10.0);
            }
            section_label(ui, "Pieces");
            let pieces: Vec<(String, String, Color32, bool)> = self
                .pattern
                .pieces
                .iter()
                .enumerate()
                .map(|(i, piece)| {
                    (
                        piece.name.clone(),
                        piece.id.clone(),
                        piece_color(i),
                        self.selected_piece == Some(i),
                    )
                })
                .collect();
            let mut clicked_piece = None;
            egui::Frame::new()
                .fill(surface_2())
                .stroke(Stroke::new(1.0_f32, line()))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    for (index, (name, id, color, selected)) in pieces.iter().enumerate() {
                        let (rect, response) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 32.0),
                            Sense::click(),
                        );
                        let painter = ui.painter();
                        if *selected {
                            painter.rect_filled(rect, CornerRadius::same(6), surface_3());
                        } else if response.hovered() {
                            painter.rect_filled(
                                rect,
                                CornerRadius::same(6),
                                alpha(surface_3(), 140),
                            );
                        }
                        painter.circle_filled(
                            Pos2::new(rect.left() + 14.0, rect.center().y),
                            5.0,
                            *color,
                        );
                        painter.text(
                            Pos2::new(rect.left() + 28.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            name,
                            FontId::new(12.0, FontFamily::Proportional),
                            if *selected { text() } else { muted() },
                        );
                        let layer = self
                            .pattern
                            .pieces
                            .get(index)
                            .map(|piece| piece.layer)
                            .unwrap_or(0);
                        painter.text(
                            Pos2::new(rect.right() - 8.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            format!("{id} · L{layer}"),
                            FontId::new(11.0, FontFamily::Monospace),
                            faint(),
                        );
                        if response.clicked() {
                            clicked_piece = Some(index);
                        }
                    }
                    if action_button(ui, "plus", "Add rectangle panel", false, true).clicked() {
                        self.add_panel_quick();
                    }
                });
            if let Some(index) = clicked_piece {
                self.selected_piece = Some(index);
                self.selected_vertex = None;
                self.selected_sewing = None;
            }
            if let Some(index) = self.selected_piece {
                if let Some(piece) = self.pattern.pieces.get(index) {
                    let piece_id = piece.id.clone();
                    let current_layer = piece.layer;
                    let can_delete = self.pattern.pieces.len() > 1;
                    let mut rename = false;
                    let mut delete = false;
                    let mut duplicate = false;
                    let mut mirror = false;
                    let mut layer_delta: Option<i32> = None;
                    egui::Frame::new()
                        .fill(surface_2())
                        .stroke(Stroke::new(1.0_f32, line()))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("Selected piece · {piece_id}"))
                                    .size(TEXT_CAPTION)
                                    .color(faint()),
                            );
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.piece_name_edit)
                                        .desired_width(150.0),
                                );
                                if ui.small_button("Rename").clicked() {
                                    rename = true;
                                }
                            });
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Layer").size(TEXT_CAPTION).color(muted()));
                                if icon_button(ui, "minus", "Move layer inward", false, true)
                                    .clicked()
                                {
                                    layer_delta = Some(-1);
                                }
                                ui.label(
                                    RichText::new(format!("{current_layer}"))
                                        .size(TEXT_CAPTION)
                                        .color(text()),
                                );
                                if icon_button(ui, "plus", "Move layer outward", false, true)
                                    .clicked()
                                {
                                    layer_delta = Some(1);
                                }
                                ui.label(
                                    RichText::new("higher sits outside")
                                        .size(TEXT_CAPTION)
                                        .color(faint()),
                                );
                            });
                            ui.add_space(2.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.piece_duplicate_name)
                                    .desired_width(ui.available_width())
                                    .hint_text("New piece name"),
                            );
                            ui.horizontal(|ui| {
                                if action_button(ui, "file-plus", "Duplicate", false, true)
                                    .clicked()
                                {
                                    duplicate = true;
                                }
                                if action_button(ui, "rotate-3d", "Mirror", false, true).clicked() {
                                    mirror = true;
                                }
                            });
                            ui.add_space(2.0);
                            if danger_button(ui, "trash-2", "Delete piece", can_delete).clicked() {
                                delete = true;
                            }
                        });
                    if rename {
                        self.rename_selected_piece();
                    }
                    if delete {
                        self.delete_selected_piece();
                    }
                    if duplicate {
                        self.duplicate_selected_piece();
                    }
                    if mirror {
                        self.mirror_selected_piece();
                    }
                    if let Some(delta) = layer_delta {
                        self.set_selected_piece_layer(current_layer + delta);
                    }
                }
            }
            if let Some(index) = self.selected_piece {
                let piece_info = self.pattern.pieces.get(index).map(|piece| {
                    (
                        piece.id.clone(),
                        piece
                            .outline
                            .segments
                            .iter()
                            .map(|segment| segment.id.clone())
                            .collect::<Vec<_>>(),
                    )
                });
                if let Some((piece_id, segment_ids)) = piece_info {
                    let piece_default = muslin_core::piece_allowance(&self.pattern, &piece_id);
                    if !segment_ids.contains(&self.mark_segment) {
                        self.mark_segment = segment_ids.first().cloned().unwrap_or_default();
                    }
                    ui.add_space(10.0);
                    section_label(ui, "Notches & seam allowance");
                    let markings_frame = egui::Frame::new()
                        .fill(surface_2())
                        .stroke(Stroke::new(1.0_f32, line()))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("Piece seam allowance · {piece_id}"))
                                    .size(TEXT_MICRO)
                                    .color(muted()),
                            );
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::DragValue::new(&mut self.mark_piece_allowance_mm)
                                        .speed(0.5)
                                        .range(0.0..=100.0)
                                        .suffix(" mm"),
                                );
                                if action_button(ui, "check", "Set piece", false, true).clicked() {
                                    let before = self.pattern.clone();
                                    match set_piece_seam_allowance(
                                        &mut self.pattern,
                                        &piece_id,
                                        self.mark_piece_allowance_mm,
                                    ) {
                                        Ok(()) => self.on_pattern_edited(&format!(
                                            "Set seam allowance on '{piece_id}' to {:.1} mm",
                                            self.mark_piece_allowance_mm
                                        )),
                                        Err(err) => {
                                            self.pattern = before;
                                            self.reject_edit(
                                                format!("Seam allowance: {err}"),
                                                Some(piece_id.clone()),
                                                None,
                                            );
                                        }
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Edge").size(TEXT_MICRO).color(muted()));
                                egui::ComboBox::from_id_salt("mark-segment-combo")
                                    .selected_text(self.mark_segment.clone())
                                    .width(120.0)
                                    .show_ui(ui, |ui| {
                                        for seg in &segment_ids {
                                            ui.selectable_value(
                                                &mut self.mark_segment,
                                                seg.clone(),
                                                seg,
                                            );
                                        }
                                    });
                            });
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::DragValue::new(&mut self.mark_edge_allowance_mm)
                                        .speed(0.5)
                                        .range(0.0..=100.0)
                                        .suffix(" mm"),
                                );
                                if action_button(ui, "check", "Set edge", false, true).clicked() {
                                    let before = self.pattern.clone();
                                    match set_edge_seam_allowance(
                                        &mut self.pattern,
                                        &piece_id,
                                        &self.mark_segment,
                                        self.mark_edge_allowance_mm,
                                    ) {
                                        Ok(()) => self.on_pattern_edited(&format!(
                                            "Set edge allowance on '{piece_id}.{}' to {:.1} mm",
                                            self.mark_segment, self.mark_edge_allowance_mm
                                        )),
                                        Err(err) => {
                                            self.pattern = before;
                                            self.reject_edit(
                                                format!("Edge allowance: {err}"),
                                                Some(piece_id.clone()),
                                                Some(self.mark_segment.clone()),
                                            );
                                        }
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Notch on edge")
                                    .size(TEXT_MICRO)
                                    .color(muted()),
                            );
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::DragValue::new(&mut self.mark_notch_t)
                                        .speed(0.02)
                                        .range(0.0..=1.0)
                                        .prefix("t "),
                                );
                                egui::ComboBox::from_id_salt("mark-notch-kind")
                                    .selected_text(match self.mark_notch_kind {
                                        NotchKind::Single => "Single",
                                        NotchKind::Double => "Double",
                                        NotchKind::V => "V",
                                    })
                                    .width(72.0)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut self.mark_notch_kind,
                                            NotchKind::Single,
                                            "Single",
                                        );
                                        ui.selectable_value(
                                            &mut self.mark_notch_kind,
                                            NotchKind::Double,
                                            "Double",
                                        );
                                        ui.selectable_value(
                                            &mut self.mark_notch_kind,
                                            NotchKind::V,
                                            "V",
                                        );
                                    });
                                ui.add(
                                    egui::DragValue::new(&mut self.mark_notch_depth)
                                        .speed(0.5)
                                        .range(0.5..=100.0)
                                        .suffix(" mm"),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.mark_notch_label)
                                        .hint_text("label (optional)")
                                        .desired_width(96.0),
                                );
                                if action_button(ui, "plus", "Add notch", false, true).clicked() {
                                    let label = if self.mark_notch_label.trim().is_empty() {
                                        None
                                    } else {
                                        Some(self.mark_notch_label.trim().to_owned())
                                    };
                                    let before = self.pattern.clone();
                                    match add_notch(
                                        &mut self.pattern,
                                        &piece_id,
                                        &self.mark_segment,
                                        self.mark_notch_t,
                                        self.mark_notch_kind,
                                        self.mark_notch_depth,
                                        label,
                                        None,
                                    ) {
                                        Ok(notch) => {
                                            self.mark_notch_label.clear();
                                            self.on_pattern_edited(&format!(
                                                "Added notch '{}' on {piece_id}.{}",
                                                notch.id, notch.segment
                                            ));
                                        }
                                        Err(err) => {
                                            self.pattern = before;
                                            self.reject_edit(
                                                format!("Notch: {err}"),
                                                Some(piece_id.clone()),
                                                Some(self.mark_segment.clone()),
                                            );
                                        }
                                    }
                                }
                            });
                            let notch_rows: Vec<(String, String)> = self
                                .pattern
                                .notches
                                .iter()
                                .filter(|notch| notch.piece == piece_id)
                                .map(|notch| {
                                    (
                                        notch.id.clone(),
                                        format!(
                                            "{} · {} · {:.2} · {:.1} mm",
                                            notch.segment,
                                            match notch.kind {
                                                NotchKind::Single => "single",
                                                NotchKind::Double => "double",
                                                NotchKind::V => "v",
                                            },
                                            notch.t,
                                            notch.depth_mm
                                        ),
                                    )
                                })
                                .collect();
                            if notch_rows.is_empty() {
                                ui.label(
                                    RichText::new("No notches on this piece.")
                                        .size(TEXT_MICRO)
                                        .color(faint()),
                                );
                            }
                            for (notch_id, detail) in notch_rows {
                                ui.horizontal(|ui| {
                                    let text = format!("{notch_id} · {detail}");
                                    let width = (ui.available_width() - 38.0).max(60.0);
                                    ui.add_sized(
                                        [width, 20.0],
                                        egui::Label::new(
                                            RichText::new(text).size(TEXT_MICRO).color(muted()),
                                        )
                                        .truncate(),
                                    );
                                    if icon_button(ui, "trash-2", "Remove notch", false, true)
                                        .clicked()
                                    {
                                        let before = self.pattern.clone();
                                        match remove_notch(&mut self.pattern, &notch_id) {
                                            Ok(_) => self.on_pattern_edited(&format!(
                                                "Removed notch '{notch_id}'"
                                            )),
                                            Err(err) => {
                                                self.pattern = before;
                                                self.reject_edit(
                                                    format!("Remove notch: {err}"),
                                                    Some(piece_id.clone()),
                                                    None,
                                                );
                                            }
                                        }
                                    }
                                });
                            }
                            if piece_default > 0.0 {
                                ui.label(
                                    RichText::new(format!(
                                        "Piece default allowance: {piece_default:.1} mm"
                                    ))
                                    .size(TEXT_MICRO)
                                    .color(faint()),
                                );
                            }
                        });
                    if self.headless_ui.as_deref() == Some("pattern-markings")
                        && self.headless_scroll_offset == 0.0
                    {
                        self.headless_scroll_offset =
                            (markings_frame.response.rect.top() - top_bar_height() - 28.0).max(0.0);
                    }
                }
            }
            let segment_info = self.selected_vertex.as_ref().and_then(|vertex| {
                let piece = self.pattern.pieces.get(vertex.piece)?;
                let segment_id = vertex.segment.clone()?;
                let segment = piece
                    .outline
                    .segments
                    .iter()
                    .find(|segment| segment.id == segment_id)?;
                Some((
                    piece.id.clone(),
                    segment_id,
                    matches!(segment.geometry, SegmentGeometry::Cubic { .. }),
                ))
            });
            if let Some((piece_id, segment_id, is_cubic)) = segment_info {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{piece_id} · {segment_id}"))
                            .size(TEXT_CAPTION)
                            .color(muted()),
                    );
                    if ui.selectable_label(!is_cubic, "Line").clicked() && is_cubic {
                        self.apply_segment_kind(SegmentKind::Line);
                    }
                    if ui.selectable_label(is_cubic, "Cubic").clicked() && !is_cubic {
                        self.apply_segment_kind(SegmentKind::Cubic);
                    }
                });
            }

            ui.add_space(10.0);
            section_label(ui, "Sewing");
            let seam_report = seam_length_report(&self.pattern, 2.0);
            let relations: Vec<(String, String, bool, bool)> = self
                .pattern
                .sewing
                .iter()
                .enumerate()
                .map(|(i, rel)| {
                    let detail = match seam_report.get(i) {
                        Some(report) => format!(
                            "{:.1}/{:.1} mm {:+.1}%",
                            report.length_a_mm, report.length_b_mm, report.diff_percent
                        ),
                        None => format!(
                            "{}.{} to {}.{}",
                            rel.a.piece, rel.a.seam, rel.b.piece, rel.b.seam
                        ),
                    };
                    let over = seam_report.get(i).is_some_and(|r| r.over_tolerance);
                    (
                        rel.name.clone(),
                        format!("S{} {}", rel.stage, detail),
                        self.selected_sewing == Some(i),
                        over,
                    )
                })
                .collect();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{} mapped seams", relations.len()))
                        .size(TEXT_CAPTION)
                        .color(muted()),
                );
            });
            let mut clicked_sewing = None;
            let sewing_frame = egui::Frame::new()
                .fill(surface_2())
                .stroke(Stroke::new(1.0_f32, line()))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    if relations.is_empty() {
                        ui.label(
                            RichText::new("No sewing relations yet.")
                                .size(TEXT_CAPTION)
                                .color(faint()),
                        );
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("sewing-scroll")
                        .max_height(176.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (index, (name, detail, selected, over)) in
                                relations.iter().enumerate()
                            {
                                let (rect, response) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 34.0),
                                    Sense::click(),
                                );
                                let painter = ui.painter_at(rect);
                                if *selected {
                                    painter.rect_filled(rect, CornerRadius::same(6), surface_3());
                                    painter.rect_stroke(
                                        rect,
                                        CornerRadius::same(6),
                                        Stroke::new(1.0_f32, line_strong()),
                                        StrokeKind::Inside,
                                    );
                                } else if response.hovered() {
                                    painter.rect_filled(
                                        rect,
                                        CornerRadius::same(6),
                                        alpha(surface_3(), 140),
                                    );
                                }
                                let icon_rect = Rect::from_center_size(
                                    Pos2::new(rect.left() + 15.0, rect.center().y),
                                    Vec2::splat(14.0),
                                );
                                draw_icon(
                                    &painter,
                                    icon_rect,
                                    "scissors",
                                    if *selected { info() } else { faint() },
                                    1.4,
                                );
                                painter.text(
                                    Pos2::new(rect.left() + 29.0, rect.center().y - 7.0),
                                    Align2::LEFT_CENTER,
                                    name,
                                    FontId::new(12.0, FontFamily::Proportional),
                                    if *selected { text() } else { muted() },
                                );
                                painter.text(
                                    Pos2::new(rect.left() + 29.0, rect.center().y + 8.0),
                                    Align2::LEFT_CENTER,
                                    detail,
                                    FontId::new(11.0, FontFamily::Monospace),
                                    if *over { warning() } else { faint() },
                                );
                                if response.clicked() {
                                    clicked_sewing = Some(index);
                                }
                            }
                        });
                    if !seam_report.is_empty() {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Seam pair lengths and mismatch")
                                .size(TEXT_CAPTION)
                                .color(faint()),
                        );
                        for report in &seam_report {
                            let color = if report.over_tolerance {
                                warning()
                            } else {
                                success()
                            };
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{}: {:.1} / {:.1} mm",
                                        report.name, report.length_a_mm, report.length_b_mm
                                    ))
                                    .size(TEXT_CAPTION)
                                    .color(muted()),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{:+.1} mm ({:+.1}%)",
                                            report.diff_mm, report.diff_percent
                                        ))
                                        .font(FontId::new(11.0, FontFamily::Monospace))
                                        .color(color),
                                    );
                                });
                            });
                        }
                    }
                    if action_button(ui, "plus", "Sew seams", false, true).clicked() {
                        let defaults = self
                            .pattern
                            .pieces
                            .iter()
                            .filter(|p| !p.seam_lines.is_empty())
                            .take(2)
                            .collect::<Vec<_>>();
                        if !defaults.is_empty() {
                            let first = &defaults[0];
                            let second = defaults.get(1).unwrap_or(&defaults[0]);
                            self.sewing_form = SewingForm {
                                piece_a: first.id.clone(),
                                seam_a: first.seam_lines[0].id.clone(),
                                piece_b: second.id.clone(),
                                seam_b: second.seam_lines[0].id.clone(),
                                reverse_b: false,
                                stage: "0".to_owned(),
                                start_step: String::new(),
                                release_step: String::new(),
                                ease: None,
                            };
                        }
                        self.modal = Some(ModalKind::AddSewing);
                    }
                });
            if matches!(
                self.headless_ui.as_deref(),
                Some("sewing") | Some("sewing-timing") | Some("mismatch")
            ) {
                ui.scroll_to_rect(sewing_frame.response.rect, Some(Align::Min));
            }
            if let Some(index) = clicked_sewing {
                self.selected_sewing = Some(index);
                self.selected_vertex = None;
                if let Some(rel) = self.pattern.sewing.get(index) {
                    self.selected_piece = self
                        .pattern
                        .pieces
                        .iter()
                        .position(|piece| piece.id == rel.a.piece);
                    self.status_message = format!(
                        "Sewing '{}': {}.{} to {}.{} (reverse_b: {})",
                        rel.name, rel.a.piece, rel.a.seam, rel.b.piece, rel.b.seam, rel.reverse_b
                    );
                }
            }
            let mut sewing_timing_top: Option<f32> = None;
            if let Some(index) = self.selected_sewing {
                if let Some(rel) = self.pattern.sewing.get(index).cloned() {
                    ui.horizontal(|ui| {
                        if action_button(ui, "minus", "Stage -", false, rel.stage > 0).clicked() {
                            self.change_sewing_stage(index, rel.stage.saturating_sub(1));
                        }
                        ui.label(
                            RichText::new(format!("stage {}", rel.stage))
                                .size(TEXT_CAPTION)
                                .color(muted()),
                        );
                        if action_button(ui, "plus", "Stage +", false, rel.stage < 999).clicked() {
                            self.change_sewing_stage(index, rel.stage + 1);
                        }
                    });
                    let mut start_text = rel
                        .start_step
                        .map(|value| value.to_string())
                        .unwrap_or_default();
                    let mut release_text = rel
                        .release_step
                        .map(|value| value.to_string())
                        .unwrap_or_default();
                    let mut timing_changed = false;
                    let mut clear_timing = false;
                    sewing_timing_top = Some(ui.cursor().top());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Start step")
                                    .size(TEXT_CAPTION)
                                    .color(faint()),
                            );
                            let start_resp = ui.add(
                                egui::TextEdit::singleline(&mut start_text)
                                    .desired_width(84.0)
                                    .hint_text("stage"),
                            );
                            if start_resp.changed() {
                                timing_changed = true;
                            }
                        });
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Release").size(TEXT_CAPTION).color(faint()));
                            let release_resp = ui.add(
                                egui::TextEdit::singleline(&mut release_text)
                                    .desired_width(84.0)
                                    .hint_text("never"),
                            );
                            if release_resp.changed() {
                                timing_changed = true;
                            }
                        });
                    });
                    if action_button(
                        ui,
                        "rotate-ccw",
                        "Clear timing",
                        false,
                        rel.start_step.is_some() || rel.release_step.is_some(),
                    )
                    .clicked()
                    {
                        clear_timing = true;
                    }
                    if clear_timing {
                        let before = self.pattern.clone();
                        match set_sewing_timing(&mut self.pattern, &rel.id, None, None) {
                            Ok(()) => self.on_pattern_edited(&format!(
                                "Cleared sewing timing for '{}'",
                                rel.id
                            )),
                            Err(err) => {
                                self.pattern = before;
                                self.status_message =
                                    format!("Could not clear sewing timing: {err}");
                            }
                        }
                    }
                    if timing_changed {
                        let parse_optional = |text: &str| -> Result<Option<usize>, ()> {
                            let trimmed = text.trim();
                            if trimmed.is_empty() {
                                return Ok(None);
                            }
                            match trimmed.parse::<usize>() {
                                Ok(value) if value >= 1 => Ok(Some(value)),
                                _ => Err(()),
                            }
                        };
                        let before = self.pattern.clone();
                        match (parse_optional(&start_text), parse_optional(&release_text)) {
                            (Ok(start), Ok(release)) => {
                                match set_sewing_timing(&mut self.pattern, &rel.id, start, release)
                                {
                                    Ok(()) => self.on_pattern_edited(&format!(
                                        "Updated sewing timing for '{}'",
                                        rel.id
                                    )),
                                    Err(err) => {
                                        self.pattern = before;
                                        self.status_message =
                                            format!("Could not set sewing timing: {err}");
                                    }
                                }
                            }
                            _ => {
                                self.status_message =
                                    "Sewing timing values must be whole numbers of 1 or more."
                                        .to_owned();
                            }
                        }
                    }
                    let label = format!("Remove sewing '{}'", rel.name);
                    if danger_button(ui, "trash-2", &label, true).clicked() {
                        self.remove_selected_sewing();
                    }
                }
            }
            if self.headless_ui.as_deref() == Some("sewing-timing")
                && self.headless_scroll_offset == 0.0
            {
                if let Some(top) = sewing_timing_top {
                    self.headless_scroll_offset = (top - top_bar_height() - 390.0).max(0.0);
                }
            }

            ui.add_space(10.0);
            section_label(ui, "Physics");
            let physics_frame = egui::Frame::new()
                .fill(surface_2())
                .stroke(Stroke::new(1.0_f32, line()))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 5.0;
                    ui.horizontal(|ui| {
                        draw_icon(
                            ui.painter(),
                            Rect::from_min_size(ui.cursor().min, Vec2::splat(14.0)),
                            "layers",
                            faint(),
                            1.5,
                        );
                        ui.add_space(18.0);
                        ui.label(RichText::new("Fabric").size(TEXT_CAPTION).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let before = self.settings.fabric;
                            egui::ComboBox::from_id_salt("fabric-select")
                                .selected_text(self.settings.fabric.label())
                                .width(140.0)
                                .show_ui(ui, |ui| {
                                    for kind in FabricKind::ALL {
                                        ui.selectable_value(
                                            &mut self.settings.fabric,
                                            kind,
                                            kind.label(),
                                        );
                                    }
                                });
                            if before != self.settings.fabric {
                                let params = self.settings.fabric.params();
                                self.mark_config_changed(format!(
                                    "Fabric: {} ({:.0} g/m², {:.2} mm thick). Re-run to apply.",
                                    self.settings.fabric.label(),
                                    params.density_g_m2,
                                    params.thickness_mm
                                ));
                            }
                        });
                    });
                    let params = self.settings.fabric.params();
                    ui.label(
                        RichText::new(format!(
                            "{:.0} g/m² · {:.2} mm · stretch {:.2} · bend {:.2} · shear {:.2}",
                            params.density_g_m2,
                            params.thickness_mm,
                            params.stretch_stiffness,
                            params.bend_stiffness,
                            params.shear_stiffness
                        ))
                        .size(TEXT_CAPTION)
                        .color(faint()),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        draw_icon(
                            ui.painter(),
                            Rect::from_min_size(ui.cursor().min, Vec2::splat(14.0)),
                            "search",
                            faint(),
                            1.5,
                        );
                        ui.add_space(18.0);
                        ui.label(
                            RichText::new("Fabric library")
                                .size(TEXT_CAPTION)
                                .color(muted()),
                        );
                    });
                    ui.add(
                        egui::TextEdit::singleline(&mut self.fabric_search)
                            .desired_width(inspector_width() - 68.0)
                            .hint_text("Search presets by name, category, or tag"),
                    );
                    let matches = muslin_core::search_fabrics(&self.fabric_search);
                    if matches.is_empty() {
                        ui.label(
                            RichText::new("No presets match this search.")
                                .size(TEXT_CAPTION)
                                .color(faint()),
                        );
                    } else {
                        let mut picked: Option<FabricKind> = None;
                        for info in matches.iter().take(5) {
                            let selected = info.kind == self.settings.fabric;
                            let fill = if selected { surface_3() } else { surface() };
                            let stroke = if selected { brand() } else { line() };
                            let card = egui::Frame::new()
                                .fill(fill)
                                .stroke(Stroke::new(1.0_f32, stroke))
                                .corner_radius(CornerRadius::same(5))
                                .inner_margin(egui::Margin::symmetric(7, 5))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(info.name)
                                                    .size(TEXT_CAPTION)
                                                    .color(if selected { brand() } else { text() }),
                                            )
                                            .sense(Sense::click()),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} · {:.0} g/m²",
                                                        info.category, info.params.density_g_m2
                                                    ))
                                                    .size(TEXT_MICRO)
                                                    .color(faint()),
                                                );
                                            },
                                        );
                                    });
                                })
                                .response
                                .interact(Sense::click())
                                .on_hover_text(format!(
                                    "{} ({:.2} mm, bend {:.2}, shear {:.2})",
                                    info.description,
                                    info.params.thickness_mm,
                                    info.params.bend_stiffness,
                                    info.params.shear_stiffness
                                ));
                            if card.clicked() {
                                picked = Some(info.kind);
                            }
                        }
                        if matches.len() > 5 {
                            ui.label(
                                RichText::new(format!(
                                    "Showing 5 of {} presets. Type to narrow the list.",
                                    matches.len()
                                ))
                                .size(TEXT_MICRO)
                                .color(faint()),
                            );
                        }
                        if let Some(kind) = picked {
                            let before = self.settings.fabric;
                            self.settings.fabric = kind;
                            if before != kind {
                                let params = kind.params();
                                self.mark_config_changed(format!(
                                    "Fabric: {} ({:.0} g/m², {:.2} mm thick). Re-run to apply.",
                                    kind.label(),
                                    params.density_g_m2,
                                    params.thickness_mm
                                ));
                            }
                        }
                    }
                    ui.add_space(2.0);
                    let mut changed = false;
                    changed |= slider(
                        ui,
                        &mut self.settings.wind_speed_m_s,
                        0.0..=20.0,
                        "Wind m/s",
                        1,
                    )
                    .changed();
                    changed |= slider(
                        ui,
                        &mut self.settings.wind_gust_m_s,
                        0.0..=20.0,
                        "Gust m/s",
                        1,
                    )
                    .changed();
                    let mut wind_dir = self.settings.wind_direction_deg as f64;
                    if slider(ui, &mut wind_dir, 0.0..=360.0, "Wind dir", 0).changed() {
                        self.settings.wind_direction_deg = wind_dir as f32;
                        changed = true;
                    }
                    changed |= slider(
                        ui,
                        &mut self.settings.pressure_pa,
                        -150.0..=150.0,
                        "Pressure Pa",
                        0,
                    )
                    .changed();
                    changed |= checkbox(
                        ui,
                        &mut self.settings.pressure_selected_only,
                        "Pressure on selected piece only",
                    )
                    .changed();
                    changed |=
                        checkbox(ui, &mut self.settings.self_collision, "Self-collision").changed();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Layer gap").size(TEXT_CAPTION).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let response = ui.add(
                                egui::DragValue::new(&mut self.settings.layer_gap_mm)
                                    .range(0.0..=20.0)
                                    .speed(0.1)
                                    .suffix(" mm"),
                            );
                            changed |= response.changed();
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Pressure mode")
                                .size(TEXT_CAPTION)
                                .color(muted()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let before = self.settings.pressure_mode;
                            egui::ComboBox::from_id_salt("pressure-mode-select")
                                .selected_text(match self.settings.pressure_mode {
                                    PressureMode::Direct => "Direct",
                                    PressureMode::Implicit => "Implicit (CFL)",
                                })
                                .width(140.0)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.settings.pressure_mode,
                                        PressureMode::Direct,
                                        "Direct",
                                    );
                                    ui.selectable_value(
                                        &mut self.settings.pressure_mode,
                                        PressureMode::Implicit,
                                        "Implicit (CFL)",
                                    );
                                });
                            changed |= before != self.settings.pressure_mode;
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Solver").size(TEXT_CAPTION).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let before = self.settings.solver;
                            egui::ComboBox::from_id_salt("solver-select")
                                .selected_text(match self.settings.solver {
                                    SolverKind::Pbd => "PBD",
                                    SolverKind::Xpbd => "XPBD (eval)",
                                })
                                .width(140.0)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.settings.solver,
                                        SolverKind::Pbd,
                                        "PBD",
                                    );
                                    ui.selectable_value(
                                        &mut self.settings.solver,
                                        SolverKind::Xpbd,
                                        "XPBD (eval)",
                                    );
                                });
                            changed |= before != self.settings.solver;
                        });
                    });
                    if let Some(piece_id) = self
                        .selected_piece
                        .and_then(|index| self.pattern.pieces.get(index))
                        .map(|piece| piece.id.clone())
                    {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Fabric · {piece_id}"))
                                    .size(TEXT_CAPTION)
                                    .color(muted()),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let current = self.settings.piece_fabrics.get(&piece_id).copied();
                                let before = current;
                                egui::ComboBox::from_id_salt("piece-fabric-select")
                                    .selected_text(
                                        current
                                            .map(|kind| kind.label())
                                            .unwrap_or("Use global fabric"),
                                    )
                                    .width(140.0)
                                    .show_ui(ui, |ui| {
                                        if ui
                                            .selectable_label(
                                                current.is_none(),
                                                "Use global fabric",
                                            )
                                            .clicked()
                                        {
                                            self.settings.piece_fabrics.remove(&piece_id);
                                        }
                                        for kind in FabricKind::ALL {
                                            if ui
                                                .selectable_label(
                                                    current == Some(kind),
                                                    kind.label(),
                                                )
                                                .clicked()
                                            {
                                                self.settings
                                                    .piece_fabrics
                                                    .insert(piece_id.clone(), kind);
                                            }
                                        }
                                    });
                                changed |=
                                    before != self.settings.piece_fabrics.get(&piece_id).copied();
                            });
                        });
                        if !self.settings.piece_fabrics.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "{} per-piece override(s)",
                                    self.settings.piece_fabrics.len()
                                ))
                                .size(TEXT_CAPTION)
                                .color(faint()),
                            );
                        }
                    }
                    if changed {
                        self.mark_config_changed(
                            "Physics settings changed. Re-run to apply.".to_owned(),
                        );
                    }
                });
            if matches!(
                self.headless_ui.as_deref(),
                Some("physics") | Some("fabric-library")
            ) && self.headless_scroll_offset == 0.0
            {
                self.headless_scroll_offset =
                    (physics_frame.response.rect.top() - top_bar_height() - 8.0).max(0.0);
            }

            ui.add_space(10.0);
            section_label(ui, "Studio");
            let viewport_aspect = if self.viewport_texture_size[0] > 0 {
                self.viewport_texture_size[0] as f32 / self.viewport_texture_size[1].max(1) as f32
            } else {
                1.0
            };
            let studio_frame = egui::Frame::new()
                .fill(surface_2())
                .stroke(Stroke::new(1.0_f32, line()))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 5.0;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Camera").size(TEXT_CAPTION).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Reset").clicked() {
                                self.camera = Camera::default();
                                self.fit_to_garment = false;
                                self.viewport_dirty = true;
                            }
                            if ui.small_button("Fit").clicked() {
                                self.fit_camera_to_garment(viewport_aspect);
                            }
                            if ui.small_button("Focus").clicked() {
                                self.focus_selected_piece(viewport_aspect);
                            }
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        for preset in CameraPreset::ALL {
                            if ui
                                .selectable_label(false, preset.label())
                                .on_hover_text(format!("Camera preset: {}", preset.label()))
                                .clicked()
                            {
                                self.camera.apply_preset(preset);
                                self.fit_to_garment = false;
                                self.viewport_dirty = true;
                            }
                        }
                    });
                    let mut ortho = self.camera.orthographic;
                    if checkbox(ui, &mut ortho, "Orthographic projection").changed() {
                        self.camera.orthographic = ortho;
                        self.viewport_dirty = true;
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Lighting").size(TEXT_CAPTION).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let before = self.lighting;
                            egui::ComboBox::from_id_salt("lighting-select")
                                .selected_text(self.lighting.label())
                                .width(140.0)
                                .show_ui(ui, |ui| {
                                    for preset in LightingPreset::ALL {
                                        ui.selectable_value(
                                            &mut self.lighting,
                                            preset,
                                            preset.label(),
                                        );
                                    }
                                });
                            if before != self.lighting {
                                self.viewport_dirty = true;
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Background")
                                .size(TEXT_CAPTION)
                                .color(muted()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let before = self.background;
                            egui::ComboBox::from_id_salt("background-select")
                                .selected_text(self.background.label())
                                .width(140.0)
                                .show_ui(ui, |ui| {
                                    for style in BackgroundStyle::ALL {
                                        ui.selectable_value(
                                            &mut self.background,
                                            style,
                                            style.label(),
                                        );
                                    }
                                });
                            if before != self.background {
                                self.viewport_dirty = true;
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Floor").size(TEXT_CAPTION).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let before = self.floor_style;
                            egui::ComboBox::from_id_salt("floor-style-select")
                                .selected_text(self.floor_style.label())
                                .width(140.0)
                                .show_ui(ui, |ui| {
                                    for style in FloorStyle::ALL {
                                        ui.selectable_value(
                                            &mut self.floor_style,
                                            style,
                                            style.label(),
                                        );
                                    }
                                });
                            if before != self.floor_style {
                                self.viewport_dirty = true;
                            }
                        });
                    });
                    ui.label(RichText::new("Overlays").size(TEXT_CAPTION).color(muted()));
                    ui.horizontal_wrapped(|ui| {
                        let mut changed = false;
                        changed |= checkbox(ui, &mut self.show_selection, "Selection").changed();
                        changed |= checkbox(ui, &mut self.show_seams, "Seams").changed();
                        changed |= checkbox(ui, &mut self.show_pins, "Pins").changed();
                        changed |= checkbox(ui, &mut self.show_tacks, "Tacks").changed();
                        changed |= checkbox(ui, &mut self.show_collision, "Collision").changed();
                        changed |= checkbox(ui, &mut self.show_wireframe, "Wireframe").changed();
                        changed |=
                            checkbox(ui, &mut self.show_measurements, "Measurements").changed();
                        if changed {
                            self.viewport_dirty = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Turntable").size(TEXT_CAPTION).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Render").clicked() {
                                let dir = PathBuf::from(self.turntable_dir.clone());
                                let frames = self.turntable_frames;
                                let px = if self.viewport_texture_size[0] > 0 {
                                    self.viewport_texture_size
                                } else {
                                    [1400, 1400]
                                };
                                match self.render_turntable_to_dir(&dir, frames, "frame", px) {
                                    Ok(count) => {
                                        self.status_message = format!(
                                            "Rendered {count} turntable frames to {}",
                                            dir.display()
                                        );
                                    }
                                    Err(err) => {
                                        self.status_message = format!("Turntable failed: {err}");
                                    }
                                }
                            }
                            ui.add(
                                egui::DragValue::new(&mut self.turntable_frames)
                                    .range(1..=240)
                                    .speed(1)
                                    .suffix(" frames"),
                            );
                        });
                    });
                    ui.add(
                        egui::TextEdit::singleline(&mut self.turntable_dir)
                            .desired_width(inspector_width() - 68.0)
                            .hint_text("Turntable output folder"),
                    );
                });
            if self.headless_ui.as_deref() == Some("studio") && self.headless_scroll_offset == 0.0 {
                self.headless_scroll_offset =
                    (studio_frame.response.rect.top() - top_bar_height() - 8.0).max(0.0);
            }

            ui.add_space(10.0);
            section_label(ui, "Layers, tacks & pleats");
            let mut add_dart_clicked = false;
            egui::Frame::new()
                .fill(surface_2())
                .stroke(Stroke::new(1.0_f32, line()))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width((inspector_width() - 58.0).max(180.0));
                    ui.set_max_width((inspector_width() - 58.0).max(180.0));
                    ui.spacing_mut().item_spacing.y = 5.0;
                    let selected_piece = self
                        .selected_piece
                        .and_then(|index| self.pattern.pieces.get(index))
                        .map(|piece| (piece.id.clone(), piece.name.clone(), piece.layer));
                    if let Some((id, name, layer)) = selected_piece {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{name} layer"))
                                    .size(TEXT_CAPTION)
                                    .color(muted()),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let mut value = layer;
                                let response = ui.add(
                                    egui::DragValue::new(&mut value).range(-10..=10).speed(0.1),
                                );
                                if response.changed() && value != layer {
                                    match set_piece_layer(&mut self.pattern, &id, value) {
                                        Ok(()) => {
                                            self.on_pattern_edited(&format!(
                                                "Set {id} layer to {value}"
                                            ));
                                        }
                                        Err(err) => {
                                            self.status_message =
                                                format!("Could not set layer: {err}");
                                        }
                                    }
                                }
                            });
                        });
                    } else {
                        ui.label(
                            RichText::new("Select a piece to edit its layer.")
                                .size(TEXT_CAPTION)
                                .color(faint()),
                        );
                    }
                    let internal_lines_top = ui.cursor().top();
                    let piece_id = self
                        .selected_piece
                        .and_then(|index| self.pattern.pieces.get(index))
                        .map(|piece| piece.id.clone())
                        .unwrap_or_default();
                    let internal_lines: Vec<InternalLineRow> = self
                        .selected_piece
                        .and_then(|index| self.pattern.pieces.get(index))
                        .map(|piece| {
                            piece
                                .internal_lines
                                .iter()
                                .map(|line| {
                                    let detail = match line.dart {
                                        Some(dart) => format!(
                                            "Dart · {:.0}×{:.0} mm",
                                            dart.intake_mm(),
                                            dart.length_mm()
                                        ),
                                        None => format!("{:?}", line.kind),
                                    };
                                    (
                                        line.id.clone(),
                                        detail,
                                        line.dart.map(|d| (d.intake_mm(), d.length_mm())),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{} internal lines", internal_lines.len()))
                                .size(TEXT_CAPTION)
                                .color(muted()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if action_button(ui, "plus", "Place dart", false, true).clicked() {
                                add_dart_clicked = true;
                            }
                        });
                    });
                    if internal_lines.is_empty() {
                        ui.label(
                        RichText::new(
                            "Use the Dart tool to drag a dart, or place one on the selected piece.",
                        )
                        .size(TEXT_MICRO)
                        .color(faint()),
                    );
                    }
                    let mut remove_line: Option<(String, bool)> = None;
                    let mut intake_edit: Option<(String, f64)> = None;
                    let mut length_edit: Option<(String, f64)> = None;
                    let mut move_edit: Option<(String, f64, f64)> = None;
                    let mut rotate_edit: Option<(String, f64)> = None;
                    for (id, detail, dart_metrics) in &internal_lines {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{id} · {detail}"))
                                    .size(TEXT_CAPTION)
                                    .color(muted()),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button(
                                    ui,
                                    "trash-2",
                                    if dart_metrics.is_some() {
                                        "Delete dart"
                                    } else {
                                        "Remove internal line"
                                    },
                                    false,
                                    true,
                                )
                                .clicked()
                                {
                                    remove_line = Some((id.clone(), dart_metrics.is_some()));
                                }
                            });
                        });
                        if let Some((intake, length)) = dart_metrics {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Intake").size(TEXT_MICRO).color(faint()));
                                let mut intake_value = *intake;
                                if ui
                                    .add_sized(
                                        [68.0, 18.0],
                                        egui::DragValue::new(&mut intake_value)
                                            .range(1.0..=400.0)
                                            .speed(1.0)
                                            .suffix(" mm"),
                                    )
                                    .changed()
                                {
                                    intake_edit = Some((id.clone(), intake_value));
                                }
                                ui.label(RichText::new("Length").size(TEXT_MICRO).color(faint()));
                                let mut length_value = *length;
                                if ui
                                    .add_sized(
                                        [76.0, 18.0],
                                        egui::DragValue::new(&mut length_value)
                                            .range(1.0..=600.0)
                                            .speed(1.0)
                                            .suffix(" mm"),
                                    )
                                    .changed()
                                {
                                    length_edit = Some((id.clone(), length_value));
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Move X").size(TEXT_MICRO).color(faint()));
                                if icon_button(ui, "minus", "Move dart -5 mm X", false, true)
                                    .clicked()
                                {
                                    move_edit = Some((id.clone(), -5.0, 0.0));
                                }
                                if icon_button(ui, "plus", "Move dart +5 mm X", false, true)
                                    .clicked()
                                {
                                    move_edit = Some((id.clone(), 5.0, 0.0));
                                }
                                ui.label(RichText::new("Y").size(TEXT_MICRO).color(faint()));
                                if icon_button(ui, "minus", "Move dart -5 mm Y", false, true)
                                    .clicked()
                                {
                                    move_edit = Some((id.clone(), 0.0, -5.0));
                                }
                                if icon_button(ui, "plus", "Move dart +5 mm Y", false, true)
                                    .clicked()
                                {
                                    move_edit = Some((id.clone(), 0.0, 5.0));
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Rotate").size(TEXT_MICRO).color(faint()));
                                if icon_button(
                                    ui,
                                    "rotate-ccw",
                                    "Rotate dart -5 degrees",
                                    false,
                                    true,
                                )
                                .clicked()
                                {
                                    rotate_edit = Some((id.clone(), -5.0));
                                }
                                if icon_button(
                                    ui,
                                    "rotate-3d",
                                    "Rotate dart +5 degrees",
                                    false,
                                    true,
                                )
                                .clicked()
                                {
                                    rotate_edit = Some((id.clone(), 5.0));
                                }
                            });
                        }
                    }
                    if add_dart_clicked {
                        if let Err(err) = self.add_default_dart_at_selected() {
                            self.status_message = format!("Could not place dart: {err}");
                        }
                    }
                    if let Some((line_id, is_dart)) = remove_line {
                        if is_dart {
                            match remove_dart(&mut self.pattern, &piece_id, &line_id) {
                                Ok(()) => self
                                    .on_pattern_edited_live(&format!("Deleted dart '{line_id}'")),
                                Err(err) => {
                                    self.status_message = format!("Could not delete dart: {err}");
                                }
                            }
                        } else {
                            self.remove_internal_line_from_selected(&line_id);
                        }
                    }
                    if let Some((line_id, value)) = intake_edit {
                        let before = self.pattern.clone();
                        match resize_dart(&mut self.pattern, &piece_id, &line_id, Some(value), None)
                        {
                            Ok(()) => self.on_pattern_edited_live(&format!(
                                "Resized dart '{line_id}' intake to {value:.0} mm"
                            )),
                            Err(err) => {
                                self.pattern = before;
                                self.status_message = format!("Could not resize dart: {err}");
                            }
                        }
                    }
                    if let Some((line_id, value)) = length_edit {
                        let before = self.pattern.clone();
                        match resize_dart(&mut self.pattern, &piece_id, &line_id, None, Some(value))
                        {
                            Ok(()) => self.on_pattern_edited_live(&format!(
                                "Resized dart '{line_id}' length to {value:.0} mm"
                            )),
                            Err(err) => {
                                self.pattern = before;
                                self.status_message = format!("Could not resize dart: {err}");
                            }
                        }
                    }
                    if let Some((line_id, dx, dy)) = move_edit {
                        let before = self.pattern.clone();
                        match move_dart(&mut self.pattern, &piece_id, &line_id, dx, dy) {
                            Ok(()) => self.on_pattern_edited_live(&format!(
                                "Moved dart '{line_id}' by ({dx:+.0}, {dy:+.0}) mm"
                            )),
                            Err(err) => {
                                self.pattern = before;
                                self.status_message = format!("Could not move dart: {err}");
                            }
                        }
                    }
                    if let Some((line_id, degrees)) = rotate_edit {
                        let before = self.pattern.clone();
                        match rotate_dart(&mut self.pattern, &piece_id, &line_id, degrees) {
                            Ok(()) => self.on_pattern_edited_live(&format!(
                                "Rotated dart '{line_id}' by {degrees:+.0} degrees"
                            )),
                            Err(err) => {
                                self.pattern = before;
                                self.status_message = format!("Could not rotate dart: {err}");
                            }
                        }
                    }
                    if matches!(
                        self.headless_ui.as_deref(),
                        Some("dart") | Some("dart-pleat")
                    ) && self.headless_scroll_offset == 0.0
                    {
                        self.headless_scroll_offset =
                            (internal_lines_top - top_bar_height() - 24.0).max(0.0);
                    }
                    let mut remove_tack_id: Option<String> = None;
                    let mut edit_tack_id: Option<String> = None;
                    let tacks: Vec<(String, String, String)> = self
                        .pattern
                        .tacks
                        .iter()
                        .map(|tack| {
                            let target = match &tack.target {
                                TackTarget::Point { piece, .. } => format!("{piece} point"),
                                TackTarget::Line { piece, .. } => format!("{piece} line"),
                                TackTarget::Edge {
                                    piece,
                                    segment,
                                    seam,
                                } => {
                                    if let Some(seam) = seam {
                                        format!("{piece} seam {seam}")
                                    } else {
                                        format!(
                                            "{piece} edge {}",
                                            segment.as_deref().unwrap_or("?")
                                        )
                                    }
                                }
                            };
                            (tack.id.clone(), tack.name.clone(), target)
                        })
                        .collect();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{} tacks", tacks.len()))
                                .size(TEXT_CAPTION)
                                .color(muted()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if action_button(
                                ui,
                                "plus",
                                "Add",
                                false,
                                !self.pattern.pieces.is_empty(),
                            )
                            .clicked()
                            {
                                self.open_add_tack_modal();
                            }
                        });
                    });
                    if !tacks.is_empty() {
                        egui::ScrollArea::vertical()
                            .id_salt("tacks-scroll")
                            .max_height(84.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for (id, name, target) in &tacks {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{name} · {target}"))
                                                .size(TEXT_CAPTION)
                                                .color(muted()),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if icon_button(
                                                    ui,
                                                    "trash-2",
                                                    "Remove tack",
                                                    false,
                                                    true,
                                                )
                                                .clicked()
                                                {
                                                    remove_tack_id = Some(id.clone());
                                                }
                                                if icon_button(
                                                    ui,
                                                    "pen-line",
                                                    "Edit tack",
                                                    false,
                                                    true,
                                                )
                                                .clicked()
                                                {
                                                    edit_tack_id = Some(id.clone());
                                                }
                                            },
                                        );
                                    });
                                }
                            });
                    }
                    if let Some(id) = remove_tack_id {
                        match remove_tack(&mut self.pattern, &id) {
                            Ok(()) => self.on_pattern_edited(&format!("Removed tack '{id}'")),
                            Err(err) => {
                                self.status_message = format!("Could not remove tack: {err}");
                            }
                        }
                    }
                    if let Some(id) = edit_tack_id {
                        self.open_edit_tack_modal(&id);
                    }
                    enum PleatEdit {
                        Remove(String),
                        Resize(String, Option<f64>, Option<f64>),
                        Spacing(String, f64),
                        Fold(String, PleatKind, i32),
                        Move(String, f64, f64),
                    }
                    let mut pleat_edits: Vec<PleatEdit> = Vec::new();
                    let pleats: Vec<Pleat> = self.pattern.pleats.clone();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{} pleats", pleats.len()))
                                .size(TEXT_CAPTION)
                                .color(muted()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if action_button(
                                ui,
                                "plus",
                                "Add",
                                false,
                                !self.pattern.pieces.is_empty(),
                            )
                            .clicked()
                            {
                                self.open_add_pleat_modal();
                            }
                        });
                    });
                    if !pleats.is_empty() {
                        for pleat in &pleats {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {} ×{} · {:.0} × {:.0} mm",
                                        pleat.piece,
                                        pleat.kind.as_str(),
                                        pleat.count,
                                        pleat.width_mm,
                                        pleat.depth_mm
                                    ))
                                    .size(TEXT_CAPTION)
                                    .color(muted()),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if icon_button(ui, "trash-2", "Remove pleat", false, true)
                                        .clicked()
                                    {
                                        pleat_edits.push(PleatEdit::Remove(pleat.id.clone()));
                                    }
                                });
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Width").size(TEXT_MICRO).color(faint()));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let mut width = pleat.width_mm;
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut width)
                                                .range(1.0..=500.0)
                                                .speed(1.0)
                                                .suffix(" mm"),
                                        )
                                        .changed()
                                    {
                                        pleat_edits.push(PleatEdit::Resize(
                                            pleat.id.clone(),
                                            Some(width),
                                            None,
                                        ));
                                    }
                                });
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Depth").size(TEXT_MICRO).color(faint()));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let mut depth = pleat.depth_mm;
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut depth)
                                                .range(1.0..=200.0)
                                                .speed(1.0)
                                                .suffix(" mm"),
                                        )
                                        .changed()
                                    {
                                        pleat_edits.push(PleatEdit::Resize(
                                            pleat.id.clone(),
                                            None,
                                            Some(depth),
                                        ));
                                    }
                                });
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Spacing").size(TEXT_MICRO).color(faint()));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let mut spacing = pleat.spacing_mm;
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut spacing)
                                                .range(0.0..=500.0)
                                                .speed(1.0)
                                                .suffix(" mm"),
                                        )
                                        .changed()
                                    {
                                        pleat_edits
                                            .push(PleatEdit::Spacing(pleat.id.clone(), spacing));
                                    }
                                });
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Move X").size(TEXT_MICRO).color(faint()));
                                if icon_button(ui, "minus", "Move pleat -5 mm X", false, true)
                                    .clicked()
                                {
                                    pleat_edits.push(PleatEdit::Move(pleat.id.clone(), -5.0, 0.0));
                                }
                                if icon_button(ui, "plus", "Move pleat +5 mm X", false, true)
                                    .clicked()
                                {
                                    pleat_edits.push(PleatEdit::Move(pleat.id.clone(), 5.0, 0.0));
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Move Y").size(TEXT_MICRO).color(faint()));
                                if icon_button(ui, "minus", "Move pleat -5 mm Y", false, true)
                                    .clicked()
                                {
                                    pleat_edits.push(PleatEdit::Move(pleat.id.clone(), 0.0, -5.0));
                                }
                                if icon_button(ui, "plus", "Move pleat +5 mm Y", false, true)
                                    .clicked()
                                {
                                    pleat_edits.push(PleatEdit::Move(pleat.id.clone(), 0.0, 5.0));
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Fold").size(TEXT_MICRO).color(faint()));
                                let mut kind = pleat.kind;
                                egui::ComboBox::from_id_salt(("pleat-kind-edit", &pleat.id))
                                    .selected_text(match kind {
                                        PleatKind::Knife => "Knife",
                                        PleatKind::Box => "Box",
                                    })
                                    .width(78.0)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut kind, PleatKind::Knife, "Knife");
                                        ui.selectable_value(&mut kind, PleatKind::Box, "Box");
                                    });
                                if kind != pleat.kind {
                                    pleat_edits.push(PleatEdit::Fold(
                                        pleat.id.clone(),
                                        kind,
                                        pleat.fold_direction,
                                    ));
                                }
                                if kind == PleatKind::Knife {
                                    let mut fold = pleat.fold_direction;
                                    egui::ComboBox::from_id_salt(("pleat-fold-edit", &pleat.id))
                                        .selected_text(if fold >= 0 { "+ side" } else { "- side" })
                                        .width(78.0)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut fold, 1, "+ side");
                                            ui.selectable_value(&mut fold, -1, "- side");
                                        });
                                    if fold != pleat.fold_direction {
                                        pleat_edits.push(PleatEdit::Fold(
                                            pleat.id.clone(),
                                            kind,
                                            fold,
                                        ));
                                    }
                                } else {
                                    ui.label(
                                        RichText::new("Both sides").size(TEXT_MICRO).color(faint()),
                                    );
                                }
                            });
                            ui.add_space(4.0);
                            ui.separator();
                        }
                    }
                    for edit in pleat_edits {
                        let before = self.pattern.clone();
                        let outcome: Result<String, String> = match edit {
                            PleatEdit::Remove(id) => remove_pleat(&mut self.pattern, &id)
                                .map(|()| format!("Removed pleat '{id}'"))
                                .map_err(|err| err.to_string()),
                            PleatEdit::Resize(id, width, depth) => {
                                resize_pleat(&mut self.pattern, &id, width, depth)
                                    .map(|()| format!("Resized pleat '{id}'"))
                                    .map_err(|err| err.to_string())
                            }
                            PleatEdit::Spacing(id, spacing) => {
                                set_pleat_spacing(&mut self.pattern, &id, spacing)
                                    .map(|()| {
                                        format!("Set pleat '{id}' spacing to {spacing:.0} mm")
                                    })
                                    .map_err(|err| err.to_string())
                            }
                            PleatEdit::Fold(id, kind, direction) => {
                                set_pleat_fold(&mut self.pattern, &id, kind, direction)
                                    .map(|()| {
                                        format!(
                                            "Set pleat '{id}' to {} fold ({direction:+})",
                                            kind.as_str()
                                        )
                                    })
                                    .map_err(|err| err.to_string())
                            }
                            PleatEdit::Move(id, dx, dy) => {
                                move_pleat(&mut self.pattern, &id, dx, dy)
                                    .map(|()| {
                                        format!("Moved pleat '{id}' by ({dx:+.0}, {dy:+.0}) mm")
                                    })
                                    .map_err(|err| err.to_string())
                            }
                        };
                        match outcome {
                            Ok(message) => self.on_pattern_edited_live(&message),
                            Err(err) => {
                                self.pattern = before;
                                self.status_message = format!("Could not edit pleat: {err}");
                            }
                        }
                    }
                });

            ui.add_space(10.0);
            self.trim_panel(ui);

            ui.add_space(10.0);
            self.blocks_panel(ui);

            ui.add_space(10.0);
            self.motion_panel(ui);

            ui.add_space(10.0);
            self.rig_panel(ui);

            ui.add_space(10.0);
            section_label(ui, "Avatar");
            let avatar_frame = egui::Frame::new()
                .fill(surface_2())
                .stroke(Stroke::new(1.0_f32, line()))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(inspector_width() - 56.0);
                    ui.set_max_width(inspector_width() - 56.0);
                    ui.spacing_mut().item_spacing.y = 5.0;
                    let mut changed = false;
                    let mut size_changed = false;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Size").size(TEXT_CAPTION).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let before = self.settings.body_size;
                            egui::ComboBox::from_id_salt("body-size-select")
                                .selected_text(self.settings.body_size.label())
                                .width(140.0)
                                .show_ui(ui, |ui| {
                                    for size in [BodySize::Small, BodySize::Medium, BodySize::Large]
                                    {
                                        ui.selectable_value(
                                            &mut self.settings.body_size,
                                            size,
                                            size.label(),
                                        );
                                    }
                                });
                            size_changed = before != self.settings.body_size;
                            changed |= size_changed;
                        });
                    });
                    if size_changed {
                        self.settings.avatar_measurements = None;
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Pose").size(TEXT_CAPTION).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let before = self.settings.body_pose;
                            egui::ComboBox::from_id_salt("body-pose-select")
                                .selected_text(self.settings.body_pose.label())
                                .width(140.0)
                                .show_ui(ui, |ui| {
                                    for pose in BodyPose::ALL {
                                        ui.selectable_value(
                                            &mut self.settings.body_pose,
                                            pose,
                                            pose.label(),
                                        );
                                    }
                                });
                            changed |= before != self.settings.body_pose;
                        });
                    });
                    let current = AvatarSpec::resolve_with(
                        self.settings.body_size,
                        self.settings.body_pose,
                        self.settings.avatar_measurements,
                        self.settings.pose_blend,
                    )
                    .map(|spec| spec.measurements)
                    .unwrap_or_else(|_| AvatarMeasurements::for_size(self.settings.body_size));
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("Custom measurements (cm)")
                            .size(TEXT_CAPTION)
                            .color(faint()),
                    );
                    let labels = ["Height", "Chest", "Waist", "Hip"];
                    let ranges = [
                        (120.0_f64, 230.0_f64),
                        (60.0, 170.0),
                        (45.0, 160.0),
                        (65.0, 180.0),
                    ];
                    let mut values = [
                        current.height_cm,
                        current.chest_cm,
                        current.waist_cm,
                        current.hip_cm,
                    ];
                    let original = values;
                    for (index, label) in labels.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(*label).size(TEXT_CAPTION).color(muted()));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add(
                                    egui::DragValue::new(&mut values[index])
                                        .range(ranges[index].0..=ranges[index].1)
                                        .speed(0.2)
                                        .suffix(" cm"),
                                );
                            });
                        });
                    }
                    if values != original {
                        let candidate = AvatarMeasurements {
                            height_cm: values[0],
                            chest_cm: values[1],
                            waist_cm: values[2],
                            hip_cm: values[3],
                        };
                        if candidate.validate().is_ok() {
                            self.settings.avatar_measurements = Some(candidate);
                            changed = true;
                        }
                    }
                    if self.settings.avatar_measurements.is_some()
                        && action_button(ui, "rotate-ccw", "Use size preset", false, true).clicked()
                    {
                        self.settings.avatar_measurements = None;
                        changed = true;
                    }
                    ui.add_space(2.0);
                    let blend_enabled = self.settings.pose_blend.is_some();
                    if checkbox(ui, &mut { blend_enabled }, "Blend two poses").changed() {
                        if self.settings.pose_blend.is_some() {
                            self.settings.pose_blend = None;
                        } else {
                            let from = self.settings.body_pose;
                            let to = if from == BodyPose::TPose {
                                BodyPose::APose
                            } else {
                                BodyPose::TPose
                            };
                            self.settings.pose_blend = Some(PoseBlend { from, to, t: 0.5 });
                        }
                        changed = true;
                    }
                    if let Some(blend) = &mut self.settings.pose_blend {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("From").size(TEXT_CAPTION).color(muted()));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                egui::ComboBox::from_id_salt("pose-blend-from")
                                    .selected_text(blend.from.label())
                                    .width(120.0)
                                    .show_ui(ui, |ui| {
                                        for pose in BodyPose::ALL {
                                            if ui
                                                .selectable_value(
                                                    &mut blend.from,
                                                    pose,
                                                    pose.label(),
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                        }
                                    });
                            });
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("To").size(TEXT_CAPTION).color(muted()));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                egui::ComboBox::from_id_salt("pose-blend-to")
                                    .selected_text(blend.to.label())
                                    .width(120.0)
                                    .show_ui(ui, |ui| {
                                        for pose in BodyPose::ALL {
                                            if ui
                                                .selectable_value(&mut blend.to, pose, pose.label())
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                        }
                                    });
                            });
                        });
                        let mut blend_t = blend.t;
                        if slider(ui, &mut blend_t, 0.0..=1.0, "Blend", 2).changed() {
                            blend.t = blend_t;
                            changed = true;
                        }
                        ui.label(
                            RichText::new(format!(
                                "{} -> {} at {:.2}",
                                blend.from.label(),
                                blend.to.label(),
                                blend.t
                            ))
                            .size(TEXT_CAPTION)
                            .color(faint()),
                        );
                    }
                    let spec = AvatarSpec::resolve_with(
                        self.settings.body_size,
                        self.settings.body_pose,
                        self.settings.avatar_measurements,
                        self.settings.pose_blend,
                    )
                    .unwrap_or_else(|_| {
                        AvatarSpec::resolve(self.settings.body_size, self.settings.body_pose)
                    });
                    ui.label(
                        RichText::new(format!(
                            "{:.0} cm · chest {:.0} · waist {:.0} · hip {:.0} cm{}",
                            spec.measurements.height_cm,
                            spec.measurements.chest_cm,
                            spec.measurements.waist_cm,
                            spec.measurements.hip_cm,
                            match self.settings.pose_blend {
                                Some(blend) => format!(
                                    " · {} {}% -> {}",
                                    blend.from.label(),
                                    (blend.t * 100.0).round() as i32,
                                    blend.to.label()
                                ),
                                None => String::new(),
                            }
                        ))
                        .size(TEXT_CAPTION)
                        .color(faint()),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        draw_icon(
                            ui.painter(),
                            Rect::from_min_size(ui.cursor().min, Vec2::splat(14.0)),
                            "upload",
                            faint(),
                            1.5,
                        );
                        ui.add_space(18.0);
                        ui.label(
                            RichText::new("Imported avatar (OBJ, glTF, GLB)")
                                .size(TEXT_CAPTION)
                                .color(muted()),
                        );
                    });
                    ui.add(
                        egui::TextEdit::singleline(&mut self.avatar_import_path)
                            .desired_width(inspector_width() - 68.0)
                            .hint_text("path/to/avatar.obj or avatar.glb"),
                    );
                    let import_clicked = action_button(
                        ui,
                        "upload",
                        "Import avatar",
                        true,
                        !self.avatar_import_path.trim().is_empty(),
                    )
                    .clicked();
                    if import_clicked {
                        let path = PathBuf::from(self.avatar_import_path.trim());
                        match muslin_core::load_avatar_file(&path, 1.78) {
                            Ok(avatar) => {
                                self.avatar_import_error = None;
                                self.settings.imported_avatar = Some(avatar);
                                self.mark_config_changed(format!(
                                    "Avatar imported from {}. Re-run to drape over it.",
                                    path.display()
                                ));
                            }
                            Err(err) => {
                                self.avatar_import_error = Some(err.to_string());
                            }
                        }
                    }
                    if let Some(err) = &self.avatar_import_error {
                        ui.label(RichText::new(err).size(TEXT_CAPTION).color(danger()));
                    }
                    if let Some(avatar) = &self.settings.imported_avatar {
                        let summary = if avatar.is_animated() {
                            format!(
                                "{} · {} · animated clip '{}' ({:.2} s)",
                                avatar.name,
                                avatar.source_format,
                                avatar.animation_name().unwrap_or("clip"),
                                avatar.duration_s()
                            )
                        } else {
                            format!("{} · {} · static mesh", avatar.name, avatar.source_format)
                        };
                        egui::Frame::new()
                            .fill(surface())
                            .stroke(Stroke::new(1.0_f32, line()))
                            .corner_radius(CornerRadius::same(5))
                            .inner_margin(egui::Margin::symmetric(7, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    draw_icon(
                                        ui.painter(),
                                        Rect::from_min_size(ui.cursor().min, Vec2::splat(14.0)),
                                        "media",
                                        muted(),
                                        1.5,
                                    );
                                    ui.add_space(18.0);
                                    ui.label(
                                        RichText::new(summary).size(TEXT_CAPTION).color(text()),
                                    );
                                });
                                ui.label(
                                    RichText::new(format!(
                                        "{} vertices · {} triangles · timeline scrubs the clip",
                                        avatar.vertices_m.len(),
                                        avatar.triangles.len()
                                    ))
                                    .size(TEXT_MICRO)
                                    .color(faint()),
                                );
                            });
                        if danger_button(ui, "trash-2", "Remove imported avatar", true).clicked() {
                            self.settings.imported_avatar = None;
                            self.avatar_import_error = None;
                            self.mark_config_changed(
                                "Removed the imported avatar. Re-run to use the mannequin."
                                    .to_owned(),
                            );
                        }
                    }
                    if changed {
                        self.mark_config_changed(
                            "Avatar size, measurements, or pose changed. Re-run to apply."
                                .to_owned(),
                        );
                    }
                });
            if matches!(
                self.headless_ui.as_deref(),
                Some("measurements") | Some("avatar-import")
            ) && self.headless_scroll_offset == 0.0
            {
                self.headless_scroll_offset =
                    (avatar_frame.response.rect.top() - top_bar_height() - 8.0).max(0.0);
            }

            ui.add_space(10.0);
            section_label(ui, "Simulation");
            let fit_rows: Vec<(String, String)> = self
                .fit_metrics
                .as_ref()
                .map(|fit| {
                    vec![
                        ("Fit score".to_owned(), format!("{:.0}/100", fit.fit_score)),
                        ("Fit ok".to_owned(), format!("{}", fit.fit_ok)),
                        (
                            "Body penetration".to_owned(),
                            format!(
                                "{} ({:.1}%)",
                                fit.body_penetration_count,
                                fit.body_penetration_ratio * 100.0
                            ),
                        ),
                        (
                            "Silhouette coverage".to_owned(),
                            format!("{:.0}%", fit.silhouette_coverage * 100.0),
                        ),
                    ]
                })
                .unwrap_or_default();
            egui::Frame::new()
            .fill(surface_2())
            .stroke(Stroke::new(1.0_f32, line()))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    match self.sim_status {
                        SimStatus::Running => pill(ui, "RUNNING", warning()),
                        SimStatus::Done if self.sim_stale => pill(ui, "STALE", warning()),
                        SimStatus::Done => pill(ui, "READY", success()),
                        SimStatus::Error => pill(ui, "ERROR", danger()),
                        SimStatus::Idle => pill(ui, "IDLE", muted()),
                    };
                    if Self::uses_avatar(&self.pattern) {
                        pill(ui, "AVATAR", info());
                    }
                });
                ui.add_space(2.0);
                if let Some(result) = &self.result {
                    let s = &result.summary;
                    let rows = [
                        ("Particles", format!("{}", s.particle_count)),
                        ("Triangles", format!("{}", s.triangle_count)),
                        ("Fabric mass", format!("{:.1} g", s.fabric_mass_kg * 1000.0)),
                        ("Stitch gap max", format!("{:.2} mm", s.stitch_gap_max_mm)),
                        ("Stitch gap mean", format!("{:.3} mm", s.stitch_gap_mean_mm)),
                        ("Stretch mean", format!("{:.2}%", s.stretch_error_mean_ratio * 100.0)),
                        ("Stretch max", format!("{:.2}%", s.stretch_error_max_ratio * 100.0)),
                        ("Simulated time", format!("{:.2} s", s.simulated_time_s)),
                    ];
                    for (label, value) in rows {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(label).size(TEXT_CAPTION).color(muted()));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(value)
                                        .font(FontId::new(12.0, FontFamily::Monospace))
                                        .color(text()),
                                );
                            });
                        });
                    }
                    for (label, value) in &fit_rows {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(label).size(TEXT_CAPTION).color(muted()));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(value)
                                        .font(FontId::new(12.0, FontFamily::Monospace))
                                        .color(text()),
                                );
                            });
                        });
                    }
                } else if self.sim_running() {
                    ui.label(
                        RichText::new(format!(
                            "Solving in worker thread... {} frames received",
                            self.frames.len()
                        ))
                        .size(TEXT_CAPTION)
                        .color(muted()),
                    );
                } else if let Some(err) = &self.sim_error {
                    ui.label(RichText::new(err).size(TEXT_CAPTION).color(danger()));
                } else {
                    ui.label(
                        RichText::new("No simulation result yet. Run the solver to see the garment on the avatar.")
                            .size(TEXT_CAPTION)
                            .color(muted()),
                    );
                }
                ui.add_space(6.0);
                let running = self.sim_running();
                let label = if Self::uses_avatar(&self.pattern) {
                    "Simulate on avatar"
                } else {
                    "Simulate cloth"
                };
                if action_button(ui, if running { "rotate-3d" } else { "play" }, label, true, !running)
                    .clicked()
                {
                    self.start_simulation();
                }
                ui.add_space(4.0);
                if action_button(ui, "sparkles", "Auto-fit pattern", false, !running).clicked() {
                    self.start_auto_fit();
                }
                ui.add_space(4.0);
                if action_button(ui, "download", "Export...", false, self.result.is_some()).clicked()
                {
                    self.modal = Some(ModalKind::ExportObj);
                    self.modal_path = self
                        .pattern_path
                        .as_ref()
                        .map(|p| {
                            p.with_extension(self.export_format.extension())
                                .display()
                                .to_string()
                        })
                        .unwrap_or_else(|| {
                            format!("tshirt.{}", self.export_format.extension())
                        });
                }
            });

            ui.add_space(10.0);
            section_label(ui, "Settings");
            let settings_frame = egui::Frame::new()
                .fill(surface_2())
                .stroke(Stroke::new(1.0_f32, line()))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.label(RichText::new("Theme").size(TEXT_CAPTION).color(muted()));
                    ui.label(
                        RichText::new(
                            "Follow the system by default, or pick a light or dark theme.",
                        )
                        .size(TEXT_CAPTION)
                        .color(faint()),
                    );
                    let options = [
                        (ThemeMode::System, "System"),
                        (ThemeMode::Light, "Light"),
                        (ThemeMode::Dark, "Dark"),
                    ];
                    if let Some(mode) = segmented(ui, &options, self.theme_mode) {
                        self.theme_mode = mode;
                        save_theme_preference(mode);
                        crate::spectrum::apply(ui.ctx(), mode);
                    }
                });
            if self.headless_ui.as_deref() == Some("settings") && self.headless_scroll_offset == 0.0
            {
                self.headless_scroll_offset =
                    (settings_frame.response.rect.top() - top_bar_height() - 8.0).max(0.0);
            }
            ui.add_space(10.0);
            section_label(ui, "Run link");
            egui::Frame::new()
                .fill(surface_2())
                .stroke(Stroke::new(1.0_f32, line()))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.label(
                        RichText::new(
                            "Open a shared run link or copy the current pattern and run as a #run=v3p link with the body and avatar it uses.",
                        )
                        .size(TEXT_CAPTION)
                        .color(muted()),
                    );
                    if action_button(ui, "path", "Open or copy run link", false, true).clicked() {
                        self.modal = Some(ModalKind::RunLink);
                        self.run_link_error = None;
                        self.modal_path.clear();
                    }
                });
        }
    }

    fn draw_central(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(bg())
                    .inner_margin(egui::Margin::same(0)),
            )
            .show(ui, |ui| {
                let avail = ui.available_size();
                if self.mode == ViewMode::Ai {
                    ui.allocate_ui_with_layout(avail, Layout::top_down(Align::Min), |ui| {
                        self.draw_ai_studio(ui, avail)
                    });
                    return;
                }
                // Single inset main column: workspace card, the big view, three preview cards.
                let pad = SPACE_MD;
                ui.add_space(pad);
                let inner_w = (avail.x - pad * 2.0).max(120.0);
                let inner_h = (avail.y - pad * 2.0).max(160.0);
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    ui.allocate_ui_with_layout(
                        Vec2::new(inner_w, inner_h),
                        Layout::top_down(Align::Min),
                        |ui| {
                            let header_h = self.draw_workspace_header(ui, inner_w);
                            ui.add_space(SPACE_SM);
                            let previews_h = 128.0;
                            let view_h =
                                (inner_h - header_h - SPACE_SM - previews_h - SPACE_SM).max(120.0);
                            match self.mode {
                                ViewMode::Studio => {
                                    let left_w = (inner_w * studio_split()).floor();
                                    let right_w = inner_w - left_w - SPACE_SM;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = SPACE_SM;
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(left_w, view_h),
                                            Layout::top_down(Align::Min),
                                            |ui| self.draw_2d(ui, Vec2::new(left_w, view_h)),
                                        );
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(right_w, view_h),
                                            Layout::top_down(Align::Min),
                                            |ui| {
                                                self.draw_3d_column(ui, Vec2::new(right_w, view_h))
                                            },
                                        );
                                    });
                                }
                                ViewMode::View3d => {
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(inner_w, view_h),
                                        Layout::top_down(Align::Min),
                                        |ui| self.draw_3d_column(ui, Vec2::new(inner_w, view_h)),
                                    );
                                }
                                ViewMode::View2d => {
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(inner_w, view_h),
                                        Layout::top_down(Align::Min),
                                        |ui| self.draw_2d(ui, Vec2::new(inner_w, view_h)),
                                    );
                                }
                                ViewMode::Ai => {}
                            }
                            ui.add_space(SPACE_SM);
                            self.draw_preview_cards(ui, inner_w, previews_h);
                        },
                    );
                });
            });
    }

    /// Spectrum 2 workspace card above the main view: header row, view tabs and
    /// the rows of chips that summarise the pattern, simulation and view.
    fn draw_workspace_header(&mut self, ui: &mut Ui, width: f32) -> f32 {
        let start_y = ui.cursor().top();
        egui::Frame::new()
            .fill(surface())
            .stroke(Stroke::new(BORDER_DEFAULT, line()))
            .corner_radius(CornerRadius::same(RADIUS_PANEL as u8))
            .inner_margin(egui::Margin::symmetric(SPACE_MD as i8, SPACE_SM as i8))
            .show(ui, |ui| {
                ui.set_width((width - SPACE_MD * 2.0 - 2.0).max(80.0));
                ui.horizontal(|ui| {
                    let (tile, _) = ui.allocate_exact_size(Vec2::splat(SPACE_XL), Sense::hover());
                    ui.painter().rect_filled(
                        tile,
                        CornerRadius::same(RADIUS_SMALL as u8),
                        alpha(info(), 30),
                    );
                    let icon = match self.mode {
                        ViewMode::View3d => "rotate-3d",
                        ViewMode::Studio => "layers",
                        _ => "pen-line",
                    };
                    draw_icon(ui.painter(), tile.shrink(SPACE_XS), icon, info(), 1.5);
                    ui.label(
                        RichText::new(format!(
                            "{} · {}",
                            self.pattern.name,
                            view_mode_tab(self.mode)
                        ))
                        .size(TEXT_BODY_MEDIUM)
                        .strong()
                        .color(text()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let adapter = if self.viewport_adapter.is_empty() {
                            "wgpu viewport"
                        } else {
                            self.viewport_adapter.as_str()
                        };
                        ui.label(RichText::new(adapter).size(TEXT_CAPTION).color(faint()));
                        ui.add_space(SPACE_MD);
                        ui.label(
                            RichText::new(self.tool.hint().split('.').next().unwrap_or(""))
                                .size(TEXT_CAPTION)
                                .color(muted()),
                        );
                    });
                });
                ui.add_space(SPACE_XS);
                let options = [
                    (ViewMode::View2d, "2D Pattern"),
                    (ViewMode::View3d, "3D Drape"),
                    (ViewMode::Studio, "Studio"),
                    (ViewMode::Ai, "AI Studio"),
                ];
                if let Some(mode) = tabs(ui, &options, self.mode) {
                    self.mode = mode;
                    self.ai_preview_dirty = true;
                    self.viewport_dirty = true;
                }
                ui.add_space(SPACE_XXS);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(SPACE_XS, SPACE_XS);
                    chip(ui, "file-plus", &format!("Pattern · {}", self.pattern.name));
                    chip(
                        ui,
                        "layers",
                        &format!("Fabric · {}", self.settings.fabric.label()),
                    );
                    chip(
                        ui,
                        "pen-line",
                        &format!("{} piece(s)", self.pattern.pieces.len()),
                    );
                    if let Some(result) = &self.result {
                        chip(
                            ui,
                            "graph",
                            &format!("{} particles", result.summary.particle_count),
                        );
                        chip(
                            ui,
                            "triangle",
                            &format!("{} triangles", result.summary.triangle_count),
                        );
                    }
                    chip(
                        ui,
                        "maximize-2",
                        &format!("Zoom · {:.0}%", self.view.zoom * 100.0),
                    );
                    chip(
                        ui,
                        "table",
                        if self.snap_enabled {
                            "Snap · 5 mm on"
                        } else {
                            "Snap · off"
                        },
                    );
                });
            });
        (ui.cursor().top() - start_y).max(0.0)
    }

    /// Three equal preview cards under the main view: Pattern, UV atlas and
    /// Texture. Clicking one switches to the matching view.
    fn draw_preview_cards(&mut self, ui: &mut Ui, width: f32, height: f32) {
        let gap = SPACE_SM;
        let card_w = ((width - gap * 2.0) / 3.0).floor().max(40.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            if self
                .draw_preview_card(ui, "Pattern", "pen-line", Vec2::new(card_w, height), 0)
                .clicked()
            {
                self.mode = ViewMode::View2d;
            }
            if self
                .draw_preview_card(ui, "UV atlas", "box", Vec2::new(card_w, height), 1)
                .clicked()
            {
                self.mode = ViewMode::View2d;
            }
            if self
                .draw_preview_card(ui, "Texture", "media", Vec2::new(card_w, height), 2)
                .clicked()
            {
                self.mode = ViewMode::View3d;
                self.viewport_dirty = true;
            }
        });
    }

    fn draw_preview_card(
        &mut self,
        ui: &mut Ui,
        title: &str,
        icon: &str,
        size: Vec2,
        kind: u8,
    ) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let p = palette();
        let painter = ui.painter();
        let radius = CornerRadius::same(RADIUS_PANEL as u8);
        painter.rect_filled(rect, radius, surface_2());
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(
                BORDER_DEFAULT,
                if response.hovered() {
                    line_strong()
                } else {
                    line()
                },
            ),
            StrokeKind::Inside,
        );
        if response.has_focus() {
            paint_focus_ring(painter, rect, RADIUS_PANEL);
        }
        let active = match kind {
            0 | 1 => self.mode == ViewMode::View2d,
            _ => self.mode == ViewMode::View3d,
        };
        // Small header chip in the top-left corner.
        let label_galley = painter.layout_no_wrap(title.to_owned(), font(TEXT_CAPTION), text());
        let chip_rect = Rect::from_min_size(
            Pos2::new(rect.left() + SPACE_SM, rect.top() + SPACE_SM),
            Vec2::new(label_galley.size().x + SPACE_XL + SPACE_SM, CONTROL_SMALL),
        );
        painter.rect_filled(
            chip_rect,
            CornerRadius::same(RADIUS_CONTROL as u8),
            if active {
                p.bg_accent_muted
            } else {
                p.control_bg_rest
            },
        );
        painter.rect_stroke(
            chip_rect,
            CornerRadius::same(RADIUS_CONTROL as u8),
            Stroke::new(
                BORDER_DEFAULT,
                if active { p.focus_outline } else { line() },
            ),
            StrokeKind::Inside,
        );
        draw_icon(
            painter,
            Rect::from_center_size(
                Pos2::new(chip_rect.left() + SPACE_MD, chip_rect.center().y),
                Vec2::splat(SPACE_LG),
            ),
            icon,
            if active { p.fg_accent } else { muted() },
            1.5,
        );
        painter.text(
            Pos2::new(chip_rect.left() + SPACE_MD + SPACE_SM, chip_rect.center().y),
            Align2::LEFT_CENTER,
            title,
            font(TEXT_CAPTION),
            if active { p.fg_accent } else { text() },
        );
        let thumb = Rect::from_min_max(
            Pos2::new(rect.left() + SPACE_MD, chip_rect.bottom() + SPACE_XS),
            Pos2::new(rect.right() - SPACE_MD, rect.bottom() - SPACE_MD),
        );
        if thumb.width() < 8.0 || thumb.height() < 8.0 {
            return response;
        }
        painter.rect_filled(thumb, CornerRadius::same(RADIUS_SMALL as u8), bg());
        painter.rect_stroke(
            thumb,
            CornerRadius::same(RADIUS_SMALL as u8),
            Stroke::new(BORDER_DEFAULT, line()),
            StrokeKind::Inside,
        );
        match kind {
            0 => {
                // Pattern thumbnail: the real piece outlines, fitted to the card.
                let paths: Vec<Vec<PVec2>> = self
                    .pattern
                    .pieces
                    .iter()
                    .map(|piece| sample_path(&piece.outline, 8))
                    .collect();
                let mut min = PVec2::new(f64::INFINITY, f64::INFINITY);
                let mut max = PVec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
                for point in paths.iter().flatten() {
                    min.x = min.x.min(point.x);
                    min.y = min.y.min(point.y);
                    max.x = max.x.max(point.x);
                    max.y = max.y.max(point.y);
                }
                if min.x.is_finite() && max.x > min.x && max.y > min.y {
                    let area = thumb.shrink(SPACE_XS);
                    let sx = area.width() as f64 / (max.x - min.x);
                    let sy = area.height() as f64 / (max.y - min.y);
                    let scale = sx.min(sy);
                    let ox = area.center().x as f64 - (min.x + max.x) * 0.5 * scale;
                    let oy = area.center().y as f64 + (min.y + max.y) * 0.5 * scale;
                    let to_px =
                        |q: PVec2| Pos2::new((ox + q.x * scale) as f32, (oy - q.y * scale) as f32);
                    for (index, path) in paths.iter().enumerate() {
                        if path.len() < 2 {
                            continue;
                        }
                        let points: Vec<Pos2> = path.iter().map(|q| to_px(*q)).collect();
                        let color = piece_color(index);
                        painter.add(egui::Shape::convex_polygon(
                            points.clone(),
                            alpha(color, 110),
                            Stroke::new(1.2_f32, color),
                        ));
                    }
                }
            }
            1 => {
                // UV atlas thumbnail: the 0..1 square with a grid and one cell per piece.
                let side = thumb.width().min(thumb.height()) - SPACE_XS * 4.0;
                let atlas = Rect::from_center_size(thumb.center(), Vec2::splat(side.max(8.0)));
                painter.rect_filled(atlas, 0.0, surface());
                for step in 1..4 {
                    let t = step as f32 / 4.0;
                    let x = atlas.left() + atlas.width() * t;
                    let y = atlas.top() + atlas.height() * t;
                    painter.line_segment(
                        [Pos2::new(x, atlas.top()), Pos2::new(x, atlas.bottom())],
                        Stroke::new(BORDER_DEFAULT, line()),
                    );
                    painter.line_segment(
                        [Pos2::new(atlas.left(), y), Pos2::new(atlas.right(), y)],
                        Stroke::new(BORDER_DEFAULT, line()),
                    );
                }
                painter.rect_stroke(
                    atlas,
                    0.0,
                    Stroke::new(BORDER_DEFAULT, line_strong()),
                    StrokeKind::Inside,
                );
                let count = self.pattern.pieces.len().clamp(1, 16);
                let cols = (count as f32).sqrt().ceil() as usize;
                let cols = cols.max(1);
                let rows = count.div_ceil(cols);
                let cell = Vec2::new(atlas.width() / cols as f32, atlas.height() / rows as f32);
                for index in 0..count {
                    let col = index % cols;
                    let row = index / cols;
                    let cell_rect = Rect::from_min_size(
                        Pos2::new(
                            atlas.left() + col as f32 * cell.x + SPACE_XXS,
                            atlas.top() + row as f32 * cell.y + SPACE_XXS,
                        ),
                        Vec2::new((cell.x - SPACE_XS).max(2.0), (cell.y - SPACE_XS).max(2.0)),
                    );
                    let color = piece_color(index);
                    painter.rect_filled(
                        cell_rect,
                        CornerRadius::same(RADIUS_SMALL as u8),
                        alpha(color, 150),
                    );
                    painter.rect_stroke(
                        cell_rect,
                        CornerRadius::same(RADIUS_SMALL as u8),
                        Stroke::new(BORDER_DEFAULT, color),
                        StrokeKind::Inside,
                    );
                }
            }
            _ => {
                // Texture thumbnail: a weave checker in the piece fabric colours.
                let cols = 10usize;
                let rows = 5usize;
                let cell = Vec2::new(thumb.width() / cols as f32, thumb.height() / rows as f32);
                let pieces = self.pattern.pieces.len().max(1);
                for row in 0..rows {
                    for col in 0..cols {
                        let color = piece_color((col / 3 + row / 2) % pieces);
                        let shade = if (row + col) % 2 == 0 {
                            alpha(color, 170)
                        } else {
                            alpha(color, 90)
                        };
                        let cell_rect = Rect::from_min_size(
                            Pos2::new(
                                thumb.left() + col as f32 * cell.x,
                                thumb.top() + row as f32 * cell.y,
                            ),
                            cell,
                        );
                        painter.rect_filled(cell_rect, 0.0, shade);
                    }
                }
                painter.text(
                    Pos2::new(thumb.right() - SPACE_XS, thumb.bottom() - SPACE_XS),
                    Align2::RIGHT_BOTTOM,
                    self.settings.fabric.label(),
                    font(TEXT_CAPTION),
                    text(),
                );
            }
        }
        response
    }

    /// Headless Spectrum 2 gallery: every desktop component and state in the
    /// current scheme, shown through `--ui-demo spectrum-gallery`.
    #[allow(dead_code)]
    fn draw_spectrum_gallery(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(bg())
                    .inner_margin(egui::Margin::same(SPACE_XL as i8)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("Muslin Spectrum 2 components")
                                    .size(TEXT_TITLE_LARGE)
                                    .strong()
                                    .color(text()),
                            );
                            pill(
                                ui,
                                &format!("@adobe/spectrum-tokens {}", TOKEN_VERSION),
                                info(),
                            );
                            pill(
                                ui,
                                &format!("{} tokens", crate::spectrum_tokens::TOKEN_COUNT),
                                muted(),
                            );
                            pill(
                                ui,
                                if is_dark() {
                                    "dark scheme"
                                } else {
                                    "light scheme"
                                },
                                success(),
                            );
                        });
                        ui.label(
                            RichText::new("Every control is drawn from the generated Spectrum 2 token module. Font: Source Sans 3 (bundled, SIL OFL 1.1); Inter is the fallback; Adobe Clean is used where the machine has it.")
                                .size(TEXT_BODY_SMALL)
                                .color(muted()),
                        );
                        ui.add_space(SPACE_LG);
                        let gap = SPACE_MD;
                        let card_w = ((ui.available_width() - gap) / 2.0).floor().max(240.0);
                        let titles = [
                            "BUTTON (accent fill, secondary, disabled)",
                            "ACTIONBUTTON (quiet icon button)",
                            "SLIDER (4 px track, 16 px handle)",
                            "FIELDS (text field, number field, picker)",
                            "TABS (accent underline)",
                            "SEGMENTEDCONTROL",
                            "SWITCH AND CHECKBOX",
                            "BADGES, CHIPS AND TOOLTIP",
                            "SECTION / DISCLOSURE ROWS",
                            "FOCUS RING (2 px indicator, 2 px gap)",
                            "TYPOGRAPHY AND SPACING",
                            "S2 COMPONENTS NOT IN MUSLIN",
                        ];
                        for (row, pair) in titles.chunks(2).enumerate() {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for (col, title) in pair.iter().enumerate() {
                                    let kind = row * 2 + col;
                                    egui::Frame::new()
                                        .fill(surface_2())
                                        .stroke(Stroke::new(BORDER_DEFAULT, line()))
                                        .corner_radius(CornerRadius::same(RADIUS_PANEL as u8))
                                        .inner_margin(egui::Margin::same(SPACE_MD as i8))
                                        .show(ui, |ui| {
                                            let inner = (card_w - SPACE_XL).max(120.0);
                                            ui.vertical(|ui| {
                                                ui.set_width(inner);
                                                ui.set_max_width(inner);
                                                ui.label(
                                                    RichText::new(*title)
                                                        .size(TEXT_CAPTION)
                                                        .strong()
                                                        .color(muted()),
                                                );
                                                ui.add_space(SPACE_XS);
                                                gallery_component(ui, kind);
                                            });
                                        });
                                }
                            });
                            ui.add_space(gap);
                        }
                    });
            });
    }

    // ------------------------------------------------------------------ 3D drag handle on the cloth
    /// Particle positions currently shown in the 3D view (playback frame, else final result).
    fn cloth_frame_positions(&self) -> Option<&[Vec3]> {
        if let Some(pose) = &self.rig_preview_pose {
            if self
                .result
                .as_ref()
                .map(|result| pose.vertices_m.len() == result.positions_m.len())
                .unwrap_or(false)
            {
                return Some(pose.vertices_m.as_slice());
            }
        }
        if let Some(frame) = self.frames.get(self.current_frame) {
            if !frame.positions_m.is_empty() {
                return Some(&frame.positions_m);
            }
        }
        self.result
            .as_ref()
            .map(|result| result.positions_m.as_slice())
    }

    /// Mean world position (metres) of the selected piece's cloth particles.
    fn piece_region_mean(&self, piece_id: &str) -> Option<[f32; 3]> {
        let result = self.result.as_ref()?;
        let region = result.pieces.iter().find(|region| region.id == piece_id)?;
        let positions = self.cloth_frame_positions()?;
        let start = region.particle_range[0];
        let end = region.particle_range[1].min(positions.len());
        if start >= end {
            return None;
        }
        let mut sum = [0.0_f64; 3];
        for p in &positions[start..end] {
            sum[0] += p.x;
            sum[1] += p.y;
            sum[2] += p.z;
        }
        let n = (end - start) as f64;
        Some([
            (sum[0] / n) as f32,
            (sum[1] / n) as f32,
            (sum[2] / n) as f32,
        ])
    }

    fn project_local(&self, rect: Rect, point: [f32; 3]) -> Option<[f32; 2]> {
        muslin_render::project_to_viewport(&self.camera, rect.width(), rect.height(), point)
    }

    /// Screen position of the 3D drag handle: the cloth region mean of the selected piece.
    fn drag3d_handle_screen(&self, rect: Rect) -> Option<Pos2> {
        let piece = self.selected_piece?;
        let piece_id = self.pattern.pieces.get(piece)?.id.clone();
        let anchor = self.piece_region_mean(&piece_id)?;
        let local = self.project_local(rect, anchor)?;
        Some(Pos2::new(rect.left() + local[0], rect.top() + local[1]))
    }

    /// Screen position of the 3D rotation knob: 30 px above the move ring.
    fn drag3d_rotation_knob_screen(&self, rect: Rect) -> Option<Pos2> {
        let ring = self.drag3d_handle_screen(rect)?;
        Some(Pos2::new(ring.x, ring.y - DRAG3D_ROT_OFFSET_PX))
    }

    /// Screen-pixel Jacobian of world X and world Z (metres) at a world anchor point.
    fn drag3d_basis(&self, rect: Rect, anchor: [f32; 3]) -> Option<[[f64; 2]; 2]> {
        let step = 0.01_f32;
        let p0 = self.project_local(rect, anchor)?;
        let px = self.project_local(rect, [anchor[0] + step, anchor[1], anchor[2]])?;
        let pz = self.project_local(rect, [anchor[0], anchor[1], anchor[2] + step])?;
        let j = [
            [
                (px[0] - p0[0]) as f64 / step as f64,
                (pz[0] - p0[0]) as f64 / step as f64,
            ],
            [
                (px[1] - p0[1]) as f64 / step as f64,
                (pz[1] - p0[1]) as f64 / step as f64,
            ],
        ];
        let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
        if !det.is_finite() || det.abs() < 1e-6 {
            return None;
        }
        Some(j)
    }

    /// Solve screen delta (px) to a pattern-space translation (mm) using a saved basis.
    fn drag3d_translation_mm(basis: [[f64; 2]; 2], dx: f64, dy: f64) -> Option<PVec2> {
        let det = basis[0][0] * basis[1][1] - basis[0][1] * basis[1][0];
        if !det.is_finite() || det.abs() < 1e-6 {
            return None;
        }
        // Δscreen = J * [Δwx, Δwz]; pattern mm = (Δwx * 1000, -Δwz * 1000).
        let dwx = (dx * basis[1][1] - basis[0][1] * dy) / det;
        let dwz = (basis[0][0] * dy - dx * basis[1][0]) / det;
        Some(PVec2::new(dwx * 1000.0, -dwz * 1000.0))
    }

    fn drag3d_item_label(item: &SelectionItem) -> String {
        match item {
            SelectionItem::Point {
                piece,
                segment,
                field,
            } => match field {
                PointField::Start => format!("point '{piece}' start"),
                _ => format!("point '{piece}' {}", segment.as_deref().unwrap_or("start")),
            },
            SelectionItem::Trim { trim } => format!("trim '{trim}'"),
            SelectionItem::Buttonhole { buttonhole } => format!("buttonhole '{buttonhole}'"),
            _ => "item".to_owned(),
        }
    }

    /// Screen handles for the selected points, trims and buttonholes, mapped into the 3D view
    /// through the owning piece's cloth mean and the same pattern-plane basis as the move ring.
    fn drag3d_item_handles(
        &self,
        rect: Rect,
    ) -> Vec<(Pos2, SelectionItem, PVec2, [f32; 3], String)> {
        let mut out = Vec::new();
        for item in &self.selection {
            let (owner, anchor) = match item {
                SelectionItem::Point { piece, .. } => (
                    piece.clone(),
                    crate::selection::item_points(&self.pattern, item)
                        .first()
                        .copied(),
                ),
                SelectionItem::Trim { trim } => {
                    let owner = self
                        .pattern
                        .trims
                        .iter()
                        .find(|t| t.id == *trim)
                        .map(|t| t.piece.clone());
                    (
                        owner.unwrap_or_default(),
                        crate::selection::trim_center(&self.pattern, trim),
                    )
                }
                SelectionItem::Buttonhole { buttonhole } => {
                    let owner = self
                        .pattern
                        .buttonholes
                        .iter()
                        .find(|h| h.id == *buttonhole)
                        .map(|h| h.piece.clone());
                    (
                        owner.unwrap_or_default(),
                        crate::selection::buttonhole_center(&self.pattern, buttonhole),
                    )
                }
                _ => continue,
            };
            let Some(anchor) = anchor else { continue };
            let Some(mean) = self.piece_region_mean(&owner) else {
                continue;
            };
            let Some(centre) = crate::selection::selection_centre(
                &self.pattern,
                &[SelectionItem::Piece {
                    piece: owner.clone(),
                }],
            ) else {
                continue;
            };
            let world = [
                mean[0] + ((anchor.x - centre.x) * 0.001) as f32,
                mean[1],
                mean[2] - ((anchor.y - centre.y) * 0.001) as f32,
            ];
            let Some(local) = self.project_local(rect, world) else {
                continue;
            };
            out.push((
                Pos2::new(rect.left() + local[0], rect.top() + local[1]),
                item.clone(),
                anchor,
                world,
                owner,
            ));
        }
        out
    }

    // ------------------------------------------------------------------ skin weight paint brush
    /// Screen-space cloth vertex nearest to the pointer on the 3D view within
    /// `PAINT_PICK_RADIUS_PX`, with its rest drape position in metres. The same 60 px pick
    /// radius and rest positions as the browser rig editor (`nearestClothVertexCss`).
    fn nearest_cloth_vertex(&self, rect: Rect, pos: Pos2) -> Option<(usize, [f64; 3])> {
        let result = self.result.as_ref()?;
        let positions = &result.positions_m;
        let mut best: Option<(usize, f32)> = None;
        for (index, point) in positions.iter().enumerate() {
            let Some(local) =
                self.project_local(rect, [point.x as f32, point.y as f32, point.z as f32])
            else {
                continue;
            };
            let screen = Pos2::new(rect.left() + local[0], rect.top() + local[1]);
            let distance = screen.distance(pos);
            if distance <= PAINT_PICK_RADIUS_PX
                && best.is_none_or(|(_, best_distance)| distance < best_distance)
            {
                best = Some((index, distance));
            }
        }
        best.map(|(index, _)| {
            let point = positions[index];
            (index, [point.x, point.y, point.z])
        })
    }

    /// One skin weight brush dab at the pointer through `muslin_core::paint_skin_weights`.
    /// Returns true when a cloth vertex was under the brush and the core call ran.
    fn paint_rig_dab(&mut self, rect: Rect, pos: Pos2) -> bool {
        let Some((vertex, center)) = self.nearest_cloth_vertex(rect, pos) else {
            return false;
        };
        let joint = self.rig_form.paint_joint.clone();
        let radius = self.rig_form.paint_radius;
        let strength = self.rig_form.paint_strength;
        let falloff = self.rig_form.paint_falloff.clone();
        let outcome = match self.result.as_mut() {
            Some(result) => match result.rig.as_mut() {
                Some(rig) => paint_skin_weights(
                    rig,
                    &result.positions_m,
                    &joint,
                    center,
                    radius,
                    strength,
                    &falloff,
                )
                .map_err(|err| err.to_string()),
                None => Err("Run a simulation with Rig animation enabled first.".to_owned()),
            },
            None => Err("Run a simulation first.".to_owned()),
        };
        match outcome {
            Ok(report) => {
                self.rig_form.paint_status = format!(
                    "{} Brush centre vertex {vertex}.",
                    format_paint_report(&report)
                );
                self.status_message = format!(
                    "Painted joint '{}' on {} vertex(es) at vertex {vertex}",
                    report.joint_name, report.affected_vertices
                );
                self.viewport_dirty = true;
                self.refresh_rig_preview_after_edit();
            }
            Err(err) => {
                self.rig_form.paint_status = format!("Paint failed: {err}");
                self.status_message = self.rig_form.paint_status.clone();
            }
        }
        true
    }

    /// Recompute the live clip preview pose after a skin weight or clip edit while the
    /// preview is on, so the 3D view shows the posed cloth with the new weights.
    fn refresh_rig_preview_after_edit(&mut self) {
        if !self.rig_preview_enabled {
            return;
        }
        let clip = self.rig_form.preview_clip.clone();
        let time = self.rig_form.preview_time;
        let started = std::time::Instant::now();
        let outcome = match self.result.as_ref() {
            Some(result) => match result.rig.as_ref() {
                Some(rig) => pose_rig_clip(rig, &result.positions_m, &clip, time)
                    .map_err(|err| err.to_string()),
                None => return,
            },
            None => return,
        };
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        match outcome {
            Ok(pose) => {
                self.rig_preview_elapsed_ms = elapsed_ms;
                self.rig_preview_pose = Some(pose);
                self.viewport_dirty = true;
            }
            Err(err) => {
                self.rig_preview_enabled = false;
                self.rig_preview_pose = None;
                self.rig_form.preview_playing = false;
                self.status_message = format!("Live clip preview stopped: {err}");
                self.viewport_dirty = true;
            }
        }
    }

    /// Open a rig JSON file from the Rig panel path field. The file is core `RigData` JSON,
    /// the same format the browser rig editor downloads and imports. It is validated against
    /// the current drape vertex count before it replaces the rig.
    fn open_rig_json_from_form(&mut self) {
        let raw = self.rig_form.rig_json_path.trim().to_owned();
        let message = if raw.is_empty() {
            "Enter a rig JSON path first.".to_owned()
        } else {
            let path = PathBuf::from(&raw);
            match std::fs::read_to_string(&path)
                .map_err(|err| format!("{}: {err}", path.display()))
                .and_then(|text| {
                    serde_json::from_str::<RigData>(&text)
                        .map_err(|err| format!("not a RigData JSON: {err}"))
                }) {
                Ok(rig) => {
                    let vertex_count = self
                        .result
                        .as_ref()
                        .map(|result| result.positions_m.len())
                        .unwrap_or(0);
                    match rig.validate(vertex_count) {
                        Ok(()) => {
                            let summary = format!(
                                "Opened rig JSON {raw}: {} joints, {} clips, {} IK handle(s), {} skinned vertices",
                                rig.joints.len(),
                                rig.clips.len(),
                                rig.ik_handles.len(),
                                rig.vertex_weights.len()
                            );
                            if let Some(result) = self.result.as_mut() {
                                result.rig = Some(rig);
                            }
                            self.rig_form.sync_joint = None;
                            self.rig_form.selected_handle.clear();
                            self.rig_form.clip_name.clear();
                            self.rig_paint_before = None;
                            self.rig_paint_stroke = None;
                            self.rig_preview_enabled = false;
                            self.rig_preview_pose = None;
                            self.rig_form.preview_playing = false;
                            self.viewport_dirty = true;
                            summary
                        }
                        Err(err) => format!("Rig JSON {raw} rejected: {err}"),
                    }
                }
                Err(err) => format!("Could not open rig JSON: {err}"),
            }
        };
        self.status_message = message;
    }

    /// Undo the last skin paint stroke: restore the rig snapshot taken when the stroke started.
    fn undo_rig_paint_stroke(&mut self) {
        let message = match self.rig_paint_before.take() {
            Some(before) => {
                let count = before.vertex_weights.len();
                if let Some(result) = self.result.as_mut() {
                    result.rig = Some(before);
                    let _ = result.validate();
                }
                let message = format!("Undo restored the skin weights of {count} vertices.");
                self.rig_form.paint_status = message.clone();
                self.viewport_dirty = true;
                message
            }
            None => "No paint stroke to undo.".to_owned(),
        };
        self.status_message = message;
        self.rig_paint_stroke = None;
        self.refresh_rig_preview_after_edit();
    }

    /// Reset the skin weights to the generated skin through `muslin_core::reset_skin_weights`.
    fn reset_rig_weights(&mut self) {
        let outcome = match self.result.as_mut() {
            Some(result) => {
                let positions = &result.positions_m;
                match result.rig.as_mut() {
                    Some(rig) => reset_skin_weights(rig, positions).map_err(|err| err.to_string()),
                    None => Err("Run a simulation with Rig animation enabled first.".to_owned()),
                }
            }
            None => Err("Run a simulation first.".to_owned()),
        };
        match outcome {
            Ok(report) => {
                let message = format_paint_report(&report);
                self.rig_form.paint_status = message.clone();
                self.status_message = message;
                self.viewport_dirty = true;
            }
            Err(err) => {
                self.rig_form.paint_status = format!("Reset weights failed: {err}");
                self.status_message = self.rig_form.paint_status.clone();
            }
        }
    }

    /// Start a 3D handle drag when the pointer is within 16 px of a selected point, trim or
    /// buttonhole handle, or within 14 px of the move ring or its rotation knob (30 px above
    /// the ring).
    fn begin_drag3d(&mut self, rect: Rect, pos: Pos2) -> bool {
        let Some(piece) = self.selected_piece else {
            return false;
        };
        let Some(piece_id) = self.pattern.pieces.get(piece).map(|p| p.id.clone()) else {
            return false;
        };
        let Some(anchor) = self.piece_region_mean(&piece_id) else {
            return false;
        };
        let item_hit = self
            .drag3d_item_handles(rect)
            .into_iter()
            .filter(|(screen, _, _, _, _)| pos.distance(*screen) <= DRAG3D_ITEM_RADIUS_PX)
            .min_by(|a, b| pos.distance(a.0).total_cmp(&pos.distance(b.0)));
        if let Some((screen, item, anchor_mm, world, owner)) = item_hit {
            let Some(basis) = self.drag3d_basis(rect, world) else {
                return false;
            };
            let label = Self::drag3d_item_label(&item);
            self.drag3d = Some(Drag3d {
                kind: Drag3dKind::Item,
                piece: owner,
                item: Some(item),
                start_screen: pos,
                ring_screen: screen,
                basis,
                before: self.pattern.clone(),
                pivot: anchor_mm,
                start_angle: 0.0,
                translation_mm: PVec2::zero(),
                rotation_deg: 0.0,
            });
            self.status_message = format!("Dragging {label} on the 3D cloth");
            return true;
        }
        let Some(local) = self.project_local(rect, anchor) else {
            return false;
        };
        let handle = Pos2::new(rect.left() + local[0], rect.top() + local[1]);
        let knob = Pos2::new(handle.x, handle.y - DRAG3D_ROT_OFFSET_PX);
        let rotate = pos.distance(knob) <= 14.0;
        let translate = pos.distance(handle) <= 14.0;
        if !rotate && !translate {
            return false;
        }
        let Some(basis) = self.drag3d_basis(rect, anchor) else {
            return false;
        };
        let pivot = if rotate {
            crate::selection::selection_centre(
                &self.pattern,
                &[SelectionItem::Piece {
                    piece: piece_id.clone(),
                }],
            )
            .unwrap_or_else(PVec2::zero)
        } else {
            PVec2::zero()
        };
        let start_angle = if rotate {
            let v = Self::drag3d_translation_mm(
                basis,
                (pos.x - handle.x) as f64,
                (pos.y - handle.y) as f64,
            )
            .unwrap_or_else(PVec2::zero);
            v.y.atan2(v.x)
        } else {
            0.0
        };
        self.drag3d = Some(Drag3d {
            kind: if rotate {
                Drag3dKind::Rotate
            } else {
                Drag3dKind::Move
            },
            piece: piece_id.clone(),
            item: None,
            start_screen: pos,
            ring_screen: handle,
            basis,
            before: self.pattern.clone(),
            pivot,
            start_angle,
            translation_mm: PVec2::zero(),
            rotation_deg: 0.0,
        });
        self.status_message = if rotate {
            format!("Rotating piece '{piece_id}' on the 3D cloth")
        } else {
            format!("Dragging piece '{piece_id}' on the 3D cloth")
        };
        true
    }

    /// One 3D drag frame: one `transform_selection` piece move or rotation from the
    /// pointer-down pattern. Rotation is the change of the pointer's pattern-space angle
    /// around the ring, applied about the piece's own pattern mean.
    fn update_drag3d(&mut self, pos: Pos2) {
        let Some(drag) = self.drag3d.as_ref() else {
            return;
        };
        let kind = drag.kind;
        let piece = drag.piece.clone();
        let item = drag.item.clone();
        let before = drag.before.clone();
        let basis = drag.basis;
        let pivot = drag.pivot;
        let (translation, rotation_deg) = match kind {
            Drag3dKind::Move | Drag3dKind::Item => {
                let dx = (pos.x - drag.start_screen.x) as f64;
                let dy = (pos.y - drag.start_screen.y) as f64;
                let Some(translation) = Self::drag3d_translation_mm(basis, dx, dy) else {
                    return;
                };
                (translation, 0.0)
            }
            Drag3dKind::Rotate => {
                let dx = (pos.x - drag.ring_screen.x) as f64;
                let dy = (pos.y - drag.ring_screen.y) as f64;
                let Some(v) = Self::drag3d_translation_mm(basis, dx, dy) else {
                    return;
                };
                let angle = v.y.atan2(v.x);
                (PVec2::zero(), (angle - drag.start_angle).to_degrees())
            }
        };
        let mut candidate = before.clone();
        let transform = SelectionTransform {
            pivot,
            translation,
            rotation_deg,
        };
        let items: Vec<SelectionItem> = match kind {
            Drag3dKind::Item => item.iter().cloned().collect(),
            _ => vec![SelectionItem::Piece {
                piece: piece.clone(),
            }],
        };
        match transform_selection(&mut candidate, &items, &transform) {
            Ok(_) => {
                self.pattern = candidate;
                if let Some(drag) = self.drag3d.as_mut() {
                    drag.translation_mm = translation;
                    drag.rotation_deg = rotation_deg;
                }
                self.sim_stale = self.result.is_some();
                self.status_message = match kind {
                    Drag3dKind::Move => format!(
                        "Moving piece '{piece}' on the 3D cloth by ({:.1}, {:.1}) mm",
                        translation.x, translation.y
                    ),
                    Drag3dKind::Rotate => format!(
                        "Rotating piece '{piece}' on the 3D cloth by {:.2} deg around ({:.1}, {:.1}) mm",
                        rotation_deg, pivot.x, pivot.y
                    ),
                    Drag3dKind::Item => format!(
                        "Moving {} on the 3D cloth by ({:.1}, {:.1}) mm",
                        item.as_ref()
                            .map(Self::drag3d_item_label)
                            .unwrap_or_else(|| "item".to_owned()),
                        translation.x,
                        translation.y
                    ),
                };
            }
            Err(err) => {
                self.pattern = before;
                if let Some(drag) = self.drag3d.as_mut() {
                    drag.translation_mm = PVec2::zero();
                    drag.rotation_deg = 0.0;
                }
                self.status_message = format!("Edit rejected: {err}");
            }
        }
    }

    /// Release the 3D drag: one undo step for the whole move or rotation.
    fn finish_drag3d(&mut self) {
        let Some(drag) = self.drag3d.take() else {
            return;
        };
        if self.pattern == drag.before {
            return;
        }
        let message = match drag.kind {
            Drag3dKind::Move => format!(
                "Moved piece '{}' on the 3D cloth by ({:.2}, {:.2}) mm in one edit",
                drag.piece, drag.translation_mm.x, drag.translation_mm.y
            ),
            Drag3dKind::Rotate => format!(
                "Rotated piece '{}' on the 3D cloth by {:.2} deg around ({:.1}, {:.1}) mm in one edit",
                drag.piece, drag.rotation_deg, drag.pivot.x, drag.pivot.y
            ),
            Drag3dKind::Item => format!(
                "Moved {} on the 3D cloth by ({:.2}, {:.2}) mm in one edit",
                drag.item
                    .as_ref()
                    .map(Self::drag3d_item_label)
                    .unwrap_or_else(|| "item".to_owned()),
                drag.translation_mm.x,
                drag.translation_mm.y
            ),
        };
        self.on_pattern_edited(&message);
    }

    /// Draw self-collision contact pairs for the current frame, coloured by depth, with the
    /// pair count, deepest depth and overlay build time. Off by default (`show_collision`).
    fn draw_collision_overlay(&self, painter: &egui::Painter, rect: Rect) {
        let Some(result) = &self.result else {
            return;
        };
        let (frame_index, frame_count, positions): (usize, usize, &[Vec3]) =
            if self.frames.is_empty() {
                (0, 1, result.positions_m.as_slice())
            } else {
                let index = self.current_frame.min(self.frames.len() - 1);
                (
                    index,
                    self.frames.len(),
                    self.frames[index].positions_m.as_slice(),
                )
            };
        if positions.len() != result.positions_m.len() {
            return;
        }
        let overlay = collision_overlay_vec3(result, positions);
        for contact in &overlay.contacts {
            let [x, y, z] = contact.point_m;
            let Some(local) = self.project_local(rect, [x as f32, y as f32, z as f32]) else {
                continue;
            };
            let pos = Pos2::new(rect.left() + local[0], rect.top() + local[1]);
            let ratio = if overlay.max_depth_mm > 0.0 {
                (contact.depth_mm / overlay.max_depth_mm).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let color = if ratio > 0.5 { danger() } else { warning() };
            let radius = SPACE_XS + SPACE_SM * ratio;
            painter.circle_filled(pos, radius, alpha(color, 170));
            painter.circle_stroke(pos, radius, Stroke::new(1.0_f32, alpha(color, 230)));
        }
        let label = format!(
            "{} self-collision contact pair(s) · deepest {:.2} mm · overlay {:.2} ms · frame {}/{}",
            overlay.contact_pairs,
            overlay.max_depth_mm,
            overlay.elapsed_ms,
            frame_index + 1,
            frame_count
        );
        // Sit above the viewport hint strip (SPACE_XL tall at the bottom) so the badge
        // never overprints the drag/orbit hint text.
        let text_pos = Pos2::new(rect.left() + SPACE_MD, rect.bottom() - SPACE_XL - SPACE_MD);
        let galley =
            painter.layout_no_wrap(label, FontId::new(12.0, FontFamily::Proportional), text());
        let badge = Rect::from_min_size(
            Pos2::new(
                text_pos.x - SPACE_SM,
                text_pos.y - galley.size().y - SPACE_XS,
            ),
            galley.size() + Vec2::new(SPACE_SM * 2.0, SPACE_XS * 2.0),
        );
        painter.rect_filled(badge, RADIUS_SMALL, alpha(bg(), 210));
        painter.rect_stroke(
            badge,
            RADIUS_SMALL,
            Stroke::new(1.0_f32, alpha(line_strong(), 220)),
            StrokeKind::Inside,
        );
        painter.galley(
            Pos2::new(text_pos.x, text_pos.y - galley.size().y),
            galley,
            text(),
        );
        // Depth legend: shallow (warning) to deep (danger).
        let legend_y = badge.top() - SPACE_SM;
        for (index, (color, caption)) in [(warning(), "shallow"), (danger(), "deep")]
            .into_iter()
            .enumerate()
        {
            let x = rect.left() + SPACE_MD + index as f32 * (SPACE_XL * 2.0);
            painter.circle_filled(Pos2::new(x, legend_y), SPACE_XS, color);
            painter.text(
                Pos2::new(x + SPACE_SM, legend_y),
                Align2::LEFT_CENTER,
                caption,
                FontId::new(10.0, FontFamily::Proportional),
                muted(),
            );
        }
    }

    fn draw_drag3d_handle(&self, painter: &egui::Painter, rect: Rect) {
        let Some(pos) = self.drag3d_handle_screen(rect) else {
            return;
        };
        let moving = self
            .drag3d
            .as_ref()
            .is_some_and(|d| d.kind == Drag3dKind::Move);
        let color = if moving { success() } else { info() };
        painter.circle_filled(pos, 7.5, alpha(bg(), 220));
        painter.circle_stroke(pos, 7.5, Stroke::new(2.2_f32, color));
        painter.circle_filled(pos, 2.6, color);
        if let Some(knob) = self.drag3d_rotation_knob_screen(rect) {
            let rotating = self
                .drag3d
                .as_ref()
                .is_some_and(|d| d.kind == Drag3dKind::Rotate);
            let knob_color = if rotating { success() } else { warning() };
            painter.circle_filled(knob, 6.5, alpha(bg(), 220));
            painter.circle_stroke(knob, 6.5, Stroke::new(2.0_f32, knob_color));
            let arc: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2
                        + i as f32 / 12.0 * std::f32::consts::TAU * 0.75;
                    Pos2::new(knob.x + 3.1 * a.cos(), knob.y + 3.1 * a.sin())
                })
                .collect();
            painter.add(Shape::line(arc, Stroke::new(1.4_f32, knob_color)));
        }
        // Handles for selected points, trims and buttonholes in the 3D view.
        let active_item = self
            .drag3d
            .as_ref()
            .filter(|d| d.kind == Drag3dKind::Item)
            .and_then(|d| d.item.clone());
        for (screen, item, _, _, _) in self.drag3d_item_handles(rect) {
            let active = active_item.as_ref() == Some(&item);
            let color = if active { success() } else { info() };
            painter.circle_filled(screen, 6.0, alpha(bg(), 225));
            painter.circle_stroke(screen, 6.0, Stroke::new(2.0_f32, color));
            painter.circle_filled(screen, 2.0, color);
        }
    }

    /// Screen positions of every IK handle target on the result rig, in handle order.
    fn ik_handle_screen_positions(&self, rect: Rect) -> Vec<(String, Pos2)> {
        let Some(rig) = self.result.as_ref().and_then(|result| result.rig.as_ref()) else {
            return Vec::new();
        };
        rig.ik_handles
            .iter()
            .filter_map(|handle| {
                let target = handle.target_position_m;
                let local = self
                    .project_local(rect, [target[0] as f32, target[1] as f32, target[2] as f32])?;
                Some((
                    handle.id.clone(),
                    Pos2::new(rect.left() + local[0], rect.top() + local[1]),
                ))
            })
            .collect()
    }

    /// Draw every IK handle target of the result rig as a ring with a centre dot and four
    /// ticks. The dragged handle uses the success colour, the selected handle the brand
    /// colour, the rest the info colour.
    fn draw_ik_handles(&self, painter: &egui::Painter, rect: Rect) {
        for (id, pos) in self.ik_handle_screen_positions(rect) {
            let active = self
                .ik_drag
                .as_ref()
                .is_some_and(|drag| drag.handle_id == id);
            let selected = self.rig_form.selected_handle == id;
            let color = if active {
                success()
            } else if selected {
                brand()
            } else {
                info()
            };
            painter.circle_filled(pos, 9.0, alpha(bg(), 220));
            painter.circle_stroke(pos, 9.0, Stroke::new(2.2_f32, color));
            painter.circle_filled(pos, 2.6, color);
            for (dx, dy) in [(11.0_f32, 0.0_f32), (-11.0, 0.0), (0.0, 11.0), (0.0, -11.0)] {
                painter.line_segment(
                    [
                        Pos2::new(pos.x + dx * 0.45, pos.y + dy * 0.45),
                        Pos2::new(pos.x + dx, pos.y + dy),
                    ],
                    Stroke::new(1.4_f32, color),
                );
            }
            painter.text(
                Pos2::new(pos.x + 13.0, pos.y - 11.0),
                Align2::LEFT_BOTTOM,
                format!("IK {id}"),
                FontId::new(TEXT_MICRO, FontFamily::Proportional),
                color,
            );
        }
    }

    /// Start an IK target drag when the pointer is within 16 px of a handle target ring.
    /// Returns false so the caller falls through to the cloth drag and orbit.
    fn begin_ik_drag(&mut self, rect: Rect, pos: Pos2) -> bool {
        let hit = self
            .ik_handle_screen_positions(rect)
            .into_iter()
            .filter(|(_, screen)| pos.distance(*screen) <= IK_TARGET_HANDLE_RADIUS_PX)
            .min_by(|a, b| pos.distance(a.1).total_cmp(&pos.distance(b.1)));
        let Some((id, _screen)) = hit else {
            return false;
        };
        let Some(handle) = self
            .result
            .as_ref()
            .and_then(|result| result.rig.as_ref())
            .and_then(|rig| rig.ik_handles.iter().find(|handle| handle.id == id))
            .cloned()
        else {
            return false;
        };
        self.rig_form.selected_handle = id.clone();
        self.rig_form.target_x = handle.target_position_m[0];
        self.rig_form.target_y = handle.target_position_m[1];
        self.rig_form.target_z = handle.target_position_m[2];
        self.ik_report = None;
        self.status_message = format!(
            "Dragging IK target '{id}': X right, Y up, {:.3} m per px, X clamped to [{:.1}, {:.1}] m and Y to [{:.1}, {:.1}] m",
            muslin_core::IK_TARGET_DRAG_M_PER_PX,
            IK_TARGET_X_MIN_M,
            IK_TARGET_X_MAX_M,
            IK_TARGET_Y_MIN_M,
            IK_TARGET_Y_MAX_M
        );
        self.ik_drag = Some(IkDrag {
            handle_id: id,
            start_screen: pos,
            start_target: handle.target_position_m,
        });
        true
    }

    /// One live IK drag frame: map the pointer delta with the shared browser pad mapping,
    /// store the clamped target on the handle and solve the handle live with its iteration
    /// count. The Target X/Y/Z fields and the measured report follow the pointer.
    fn update_ik_drag(&mut self, pos: Pos2) {
        let Some(drag) = self.ik_drag.clone() else {
            return;
        };
        let dx = (pos.x - drag.start_screen.x) as f64;
        let dy = (pos.y - drag.start_screen.y) as f64;
        let Some(rig) = self.result.as_mut().and_then(|result| result.rig.as_mut()) else {
            return;
        };
        match drag_ik_target_step(rig, &drag.handle_id, drag.start_target, dx, dy) {
            Ok((report, target)) => {
                self.rig_form.target_x = target[0];
                self.rig_form.target_y = target[1];
                self.rig_form.target_z = target[2];
                self.status_message = format!(
                    "IK target '{}' at ({:.4}, {:.4}, {:.4}) m: end effector error {:.6} m before -> {:.6} m after ({} chain joints, {} iterations)",
                    report.handle_id,
                    target[0],
                    target[1],
                    target[2],
                    report.before_error_m,
                    report.after_error_m,
                    report.chain_joints,
                    report.iterations
                );
                self.ik_report = Some(report);
                self.viewport_dirty = true;
            }
            Err(err) => {
                self.status_message = format!("IK drag failed: {err}");
                self.ik_drag = None;
            }
        }
    }

    /// Release the IK target drag: the handle keeps the last clamped target and the last
    /// measured report. The Solve IK button writes the solved rotations into a clip.
    fn finish_ik_drag(&mut self) {
        let Some(drag) = self.ik_drag.take() else {
            return;
        };
        if let Some(report) = &self.ik_report {
            self.status_message = format!(
                "IK target '{}' at ({:.4}, {:.4}, {:.4}) m; live solve: {:.6} m before -> {:.6} m after ({} chain joints, {} iterations). Solve IK writes the solved rotations into the clip.",
                drag.handle_id,
                self.rig_form.target_x,
                self.rig_form.target_y,
                self.rig_form.target_z,
                report.before_error_m,
                report.after_error_m,
                report.chain_joints,
                report.iterations
            );
        }
        self.viewport_dirty = true;
    }

    /// Demo state for the `rig-ik` screenshots: the `rig` demo handle is dragged 30 px right
    /// and 20 px up (the check-web.mjs pad drag) through the same core drag step the pointer
    /// uses, and the measured report is shown. `active_drag` keeps the drag state so the
    /// dragged ring is drawn in its active colour.
    fn setup_rig_ik_demo(&mut self, active_drag: bool) {
        let Some(rig) = self.result.as_mut().and_then(|result| result.rig.as_mut()) else {
            return;
        };
        let Some(handle) = rig.ik_handles.first().cloned() else {
            return;
        };
        // Undo the demo handle offset, then drag from the rest target like the panel drag.
        let start_target = handle.target_position_m;
        let Ok((report, target)) = drag_ik_target_step(rig, &handle.id, start_target, 30.0, -20.0)
        else {
            return;
        };
        self.rig_form.selected_handle = handle.id.clone();
        self.rig_form.target_x = target[0];
        self.rig_form.target_y = target[1];
        self.rig_form.target_z = target[2];
        if active_drag {
            self.ik_drag = Some(IkDrag {
                handle_id: handle.id.clone(),
                start_screen: Pos2::ZERO,
                start_target,
            });
        }
        self.status_message = format!(
            "IK target '{}' at ({:.4}, {:.4}, {:.4}) m: end effector error {:.6} m before -> {:.6} m after ({} chain joints, {} iterations)",
            report.handle_id,
            target[0],
            target[1],
            target[2],
            report.before_error_m,
            report.after_error_m,
            report.chain_joints,
            report.iterations
        );
        self.ik_report = Some(report);
    }

    fn draw_3d_column(&mut self, ui: &mut Ui, size: Vec2) {
        let view_size = Vec2::new(size.x, (size.y - timeline_height()).max(1.0));
        let (rect, response) = ui.allocate_exact_size(view_size, Sense::click_and_drag());
        let ppp = ui.ctx().pixels_per_point();
        let px = [
            ((rect.width() * ppp).round() as u32).max(1),
            ((rect.height() * ppp).round() as u32).max(1),
        ];
        self.ensure_viewport_texture(ui.ctx(), px);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, bg());
        if let Some(texture) = &self.viewport_texture {
            painter.image(
                texture.id(),
                rect,
                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                crate::spectrum_tokens::base_color::WHITE,
            );
        } else {
            let msg = self
                .viewport_error
                .clone()
                .unwrap_or_else(|| "Rendering 3D viewport...".to_owned());
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                msg,
                FontId::new(12.0, FontFamily::Proportional),
                muted(),
            );
        }
        if self.show_collision {
            self.draw_collision_overlay(&painter, rect);
        }
        if self.rig_preview_enabled {
            if let Some(pose) = &self.rig_preview_pose {
                if let Some(result) = &self.result {
                    if let Some(rig) = result.rig.as_ref() {
                        let bone = alpha(brand(), 220);
                        for (index, joint) in rig.joints.iter().enumerate() {
                            if let Some(parent) = joint.parent {
                                let a = pose.joint_world_positions_m.get(parent).and_then(|p| {
                                    self.project_local(
                                        rect,
                                        [p[0] as f32, p[1] as f32, p[2] as f32],
                                    )
                                });
                                let b = pose.joint_world_positions_m.get(index).and_then(|p| {
                                    self.project_local(
                                        rect,
                                        [p[0] as f32, p[1] as f32, p[2] as f32],
                                    )
                                });
                                if let (Some(a), Some(b)) = (a, b) {
                                    painter.line_segment(
                                        [
                                            Pos2::new(rect.left() + a[0], rect.top() + a[1]),
                                            Pos2::new(rect.left() + b[0], rect.top() + b[1]),
                                        ],
                                        Stroke::new(1.5_f32, bone),
                                    );
                                }
                            }
                        }
                        if self.rig_form.preview_show_skeleton {
                            for p in &pose.joint_world_positions_m {
                                if let Some(pt) = self
                                    .project_local(rect, [p[0] as f32, p[1] as f32, p[2] as f32])
                                {
                                    let pos = Pos2::new(rect.left() + pt[0], rect.top() + pt[1]);
                                    painter.circle_filled(pos, 3.0, alpha(brand(), 235));
                                    painter.circle_stroke(
                                        pos,
                                        3.0,
                                        Stroke::new(1.0_f32, alpha(text(), 200)),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        self.draw_drag3d_handle(&painter, rect);
        self.draw_ik_handles(&painter, rect);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, line()), StrokeKind::Inside);
        // Top-left chip with viewport label.
        let chip_label = if self.show_retopo_overlay {
            "3D viewport · Retopo quads"
        } else {
            "3D viewport"
        };
        let chip_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 12.0, rect.top() + 12.0),
            Vec2::new(
                if self.show_retopo_overlay {
                    196.0
                } else {
                    150.0
                },
                26.0,
            ),
        );
        painter.rect_filled(chip_rect, CornerRadius::same(6), alpha(bg(), 200));
        painter.rect_stroke(
            chip_rect,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, alpha(line_strong(), 200)),
            StrokeKind::Inside,
        );
        draw_icon(
            &painter,
            Rect::from_center_size(
                Pos2::new(chip_rect.left() + 16.0, chip_rect.center().y),
                Vec2::splat(14.0),
            ),
            "rotate-3d",
            muted(),
            1.5,
        );
        painter.text(
            Pos2::new(chip_rect.left() + 28.0, chip_rect.center().y),
            Align2::LEFT_CENTER,
            chip_label,
            FontId::new(12.0, FontFamily::Proportional),
            muted(),
        );
        // Overlay toggles at the top-right.
        let buttons = [
            ("rotate-ccw", "Reset camera"),
            ("maximize-2", "Fit to garment"),
            ("box", "Orthographic / perspective"),
            ("spline", "Wireframe overlay"),
            (
                if self.show_avatar { "eye" } else { "eye-off" },
                "Toggle avatar",
            ),
            ("layers", "Toggle floor and grid"),
            ("graph", "Retopo quad overlay"),
        ];
        let mut bx = rect.right() - 12.0 - 28.0;
        let mut toggle_actions: Vec<usize> = Vec::new();
        for (index, (icon, tip)) in buttons.iter().enumerate() {
            let button_rect =
                Rect::from_min_size(Pos2::new(bx, rect.top() + 12.0), Vec2::splat(28.0));
            let id = ui.scope_id().with(("viewport-toggle", index));
            let resp = ui.interact(button_rect, id, Sense::click());
            let bg = if resp.hovered() {
                alpha(surface_3(), 230)
            } else {
                alpha(bg(), 190)
            };
            painter.rect_filled(button_rect, CornerRadius::same(6), bg);
            painter.rect_stroke(
                button_rect,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, alpha(line_strong(), 200)),
                StrokeKind::Inside,
            );
            let active = match index {
                2 => self.camera.orthographic,
                3 => self.show_wireframe,
                4 => self.show_avatar,
                5 => self.show_floor,
                6 => self.show_retopo_overlay,
                _ => false,
            };
            let color = if index == 0 || active {
                text()
            } else {
                faint()
            };
            draw_icon(&painter, button_rect.shrink(7.0), icon, color, 1.5);
            let clicked = resp.clicked();
            let _ = resp.on_hover_text(*tip);
            if clicked {
                toggle_actions.push(index);
            }
            bx -= 34.0;
        }
        if self.show_measurements {
            if let Some(result) = &self.result {
                let s = &result.summary;
                let mut lines = vec![
                    format!("FABRIC {}", self.settings.fabric.label().to_uppercase()),
                    format!(
                        "PARTICLES {}  TRIANGLES {}",
                        s.particle_count, s.triangle_count
                    ),
                    format!("FABRIC MASS {:.1} G", s.fabric_mass_kg * 1000.0),
                    format!("STITCH GAP MAX {:.2} MM", s.stitch_gap_max_mm),
                    format!(
                        "STRETCH MEAN {:.2}%  MAX {:.2}%",
                        s.stretch_error_mean_ratio * 100.0,
                        s.stretch_error_max_ratio * 100.0
                    ),
                    format!("SIM TIME {:.2} S", s.simulated_time_s),
                ];
                if let Some(index) = self.selected_piece {
                    if let Some(piece) = result.pieces.get(index) {
                        lines.push(format!("SELECTED {}", piece.id.to_uppercase()));
                    }
                }
                let panel = Rect::from_min_size(
                    Pos2::new(rect.left() + 14.0, rect.top() + 48.0),
                    Vec2::new(286.0, lines.len() as f32 * 15.0 + 16.0),
                );
                painter.rect_filled(panel, CornerRadius::same(6), alpha(bg(), 215));
                painter.rect_stroke(
                    panel,
                    CornerRadius::same(6),
                    Stroke::new(1.0_f32, alpha(line_strong(), 200)),
                    StrokeKind::Inside,
                );
                for (line_index, line) in lines.iter().enumerate() {
                    painter.text(
                        Pos2::new(
                            panel.left() + 10.0,
                            panel.top() + 8.0 + line_index as f32 * 15.0,
                        ),
                        Align2::LEFT_TOP,
                        line,
                        FontId::new(11.0, FontFamily::Monospace),
                        if line_index == 0 { muted() } else { text() },
                    );
                }
            }
        }
        // IK target rings, then the skin paint brush (Paint mode), then the 3D cloth drag
        // handles, then orbit and zoom.
        if response.drag_started() {
            if let Some(pos) = response.interact_pointer_pos() {
                let ik = self.begin_ik_drag(rect, pos);
                let painted = if !ik && self.rig_form.paint_mode {
                    self.rig_paint_before =
                        self.result.as_ref().and_then(|result| result.rig.clone());
                    if self.paint_rig_dab(rect, pos) {
                        self.rig_paint_stroke = Some(pos);
                        true
                    } else {
                        self.rig_paint_before = None;
                        false
                    }
                } else {
                    false
                };
                if !ik && !painted {
                    self.begin_drag3d(rect, pos);
                }
            }
        }
        if response.clicked() && self.rig_form.paint_mode && self.rig_paint_stroke.is_none() {
            if let Some(pos) = response.interact_pointer_pos() {
                self.rig_paint_before = self.result.as_ref().and_then(|result| result.rig.clone());
                self.paint_rig_dab(rect, pos);
            }
        }
        if self.ik_drag.is_some() {
            if response.dragged() {
                if let Some(pos) = response.interact_pointer_pos() {
                    self.update_ik_drag(pos);
                }
            }
            if response.drag_stopped() {
                self.finish_ik_drag();
            }
        } else if self.rig_paint_stroke.is_some() {
            if response.dragged() {
                if let Some(pos) = response.interact_pointer_pos() {
                    let step_moved = self
                        .rig_paint_stroke
                        .map(|last| last.distance(pos) >= PAINT_STROKE_STEP_PX)
                        .unwrap_or(false);
                    if step_moved {
                        self.rig_paint_stroke = Some(pos);
                        self.paint_rig_dab(rect, pos);
                    }
                }
            }
            if response.drag_stopped() {
                self.rig_paint_stroke = None;
            }
        } else if self.drag3d.is_some() {
            if response.dragged() {
                if let Some(pos) = response.interact_pointer_pos() {
                    self.update_drag3d(pos);
                }
            }
            if response.drag_stopped() {
                self.finish_drag3d();
            }
        } else if response.dragged() {
            let delta = response.drag_delta();
            self.camera.yaw_deg -= delta.x * 0.35;
            self.camera.pitch_deg = (self.camera.pitch_deg + delta.y * 0.25).clamp(-12.0, 65.0);
            self.viewport_dirty = true;
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.1 {
                self.camera.distance_m =
                    (self.camera.distance_m * (1.0 - scroll * 0.0015)).clamp(1.3, 12.0);
                self.viewport_dirty = true;
            }
        }
        if response.double_clicked() {
            self.camera = Camera::default();
            self.viewport_dirty = true;
        }
        if self.rig_form.paint_mode {
            if let Some(hover) = response.hover_pos() {
                if rect.contains(hover) {
                    let ring = alpha(brand(), 230);
                    painter.circle_stroke(hover, 12.0, Stroke::new(1.5_f32, ring));
                    painter.circle_filled(hover, 2.5, ring);
                }
            }
        }
        for action in toggle_actions {
            match action {
                0 => {
                    self.camera = Camera::default();
                    self.fit_to_garment = false;
                    self.viewport_dirty = true;
                }
                1 => {
                    let aspect = rect.width() / rect.height().max(1.0);
                    self.fit_camera_to_garment(aspect);
                }
                2 => {
                    self.camera.orthographic = !self.camera.orthographic;
                    self.viewport_dirty = true;
                }
                3 => {
                    self.show_wireframe = !self.show_wireframe;
                    self.viewport_dirty = true;
                }
                4 => {
                    self.show_avatar = !self.show_avatar;
                    self.viewport_dirty = true;
                }
                5 => {
                    self.show_floor = !self.show_floor;
                    self.viewport_dirty = true;
                }
                6 => {
                    self.show_retopo_overlay = !self.show_retopo_overlay;
                    self.viewport_dirty = true;
                }
                _ => {
                    self.show_floor = !self.show_floor;
                    self.viewport_dirty = true;
                }
            }
        }
        if !self.viewport_adapter.is_empty() {
            let full = format!(
                "Drag the ring on the cloth to move the selected piece, the knob above it to rotate  |  Drag to orbit  |  Scroll to zoom  |  {}",
                self.viewport_adapter
            );
            let f = FontId::new(TEXT_MICRO, FontFamily::Monospace);
            let color = alpha(crate::spectrum_tokens::base_color::WHITE, 215);
            let max_w = (rect.width() - SPACE_LG * 2.0).max(0.0);
            let mut text = full.clone();
            if painter
                .layout_no_wrap(text.clone(), f.clone(), color)
                .size()
                .x
                > max_w
            {
                let chars: Vec<char> = full.chars().collect();
                for n in (0..chars.len()).rev() {
                    let candidate = format!("{}…", chars[..n].iter().collect::<String>());
                    if painter
                        .layout_no_wrap(candidate.clone(), f.clone(), color)
                        .size()
                        .x
                        <= max_w
                        || n == 0
                    {
                        text = candidate;
                        break;
                    }
                }
            }
            painter.text(
                Pos2::new(rect.left() + SPACE_LG, rect.bottom() - SPACE_MD),
                Align2::LEFT_BOTTOM,
                text,
                f,
                color,
            );
            let hint_rect = Rect::from_min_max(
                Pos2::new(rect.left(), rect.bottom() - SPACE_XL),
                Pos2::new(rect.right(), rect.bottom()),
            );
            ui.interact(
                hint_rect,
                ui.scope_id().with("viewport-hint"),
                Sense::hover(),
            )
            .on_hover_text(full);
        }
        self.draw_timeline(ui, Vec2::new(size.x, timeline_height()));
    }

    fn ensure_viewport_texture(&mut self, ctx: &egui::Context, px: [u32; 2]) {
        if self.headless && self.viewport_texture.is_some() {
            return;
        }
        if !self.viewport_dirty
            && self.viewport_texture.is_some()
            && self.viewport_texture_size == px
        {
            return;
        }
        if self.viewport_renderer.is_none() {
            match ViewportRenderer::new() {
                Ok(renderer) => {
                    self.viewport_adapter = renderer.adapter_description();
                    self.viewport_renderer = Some(Ok(renderer));
                }
                Err(err) => {
                    self.viewport_renderer = Some(Err(err.clone()));
                    self.viewport_error = Some(format!("3D viewport unavailable: {err}"));
                }
            }
        }
        let renderer = match self.viewport_renderer.as_ref() {
            Some(Ok(renderer)) => renderer,
            Some(Err(err)) => {
                self.viewport_error = Some(format!("3D viewport unavailable: {err}"));
                return;
            }
            None => return,
        };
        match self.render_viewport_rgba(renderer, px) {
            Ok(rgba) => {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [px[0] as usize, px[1] as usize],
                    &rgba,
                );
                match &mut self.viewport_texture {
                    Some(handle) => handle.set(image, TextureOptions::LINEAR),
                    None => {
                        self.viewport_texture = Some(ctx.load_texture(
                            "muslin-viewport",
                            image,
                            TextureOptions::LINEAR,
                        ));
                    }
                }
                self.viewport_texture_size = px;
                self.viewport_dirty = false;
                self.viewport_error = None;
            }
            Err(err) => {
                self.viewport_error = Some(format!("3D render failed: {err}"));
            }
        }
    }

    fn timeline_toggle_play(&mut self) {
        self.playing = !self.playing;
        self.play_accum = 0.0;
    }

    fn timeline_step(&mut self, delta: isize) {
        if self.frames.is_empty() {
            return;
        }
        let last = self.frames.len() - 1;
        self.current_frame = (self.current_frame as isize + delta).clamp(0, last as isize) as usize;
        self.playing = false;
        self.viewport_dirty = true;
    }

    fn timeline_toggle_loop(&mut self) {
        self.loop_playback = !self.loop_playback;
    }

    fn timeline_cycle_speed(&mut self) {
        self.playback_speed = match self.playback_speed {
            speed if speed < 0.75 => 1.0,
            speed if speed < 1.5 => 2.0,
            _ => 0.5,
        };
    }

    fn draw_timeline(&mut self, ui: &mut Ui, size: Vec2) {
        let active_clip = self.selected_motion_clip();
        let mut markers: Vec<(usize, bool)> = Vec::new();
        for relation in &self.pattern.sewing {
            markers.push((relation.start_step.unwrap_or(1), false));
            if let Some(release) = relation.release_step {
                markers.push((release, true));
            }
        }
        for pin in &self.pattern.pins {
            if let Some(release) = pin.release_step {
                markers.push((release, true));
            }
        }
        for tack in &self.pattern.tacks {
            if let Some(release) = tack.release_step {
                markers.push((release, true));
            }
        }
        markers.sort_by_key(|&(step, release)| (step, release));
        let max_step = self
            .frames
            .last()
            .map(|frame| frame.step)
            .unwrap_or(1)
            .max(1);
        let panel_rect = Rect::from_min_size(ui.cursor().min, size);
        ui.painter().rect_filled(panel_rect, 0.0, surface());
        ui.painter().hline(
            panel_rect.x_range(),
            panel_rect.top() + 0.5,
            Stroke::new(1.0_f32, line()),
        );
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.add_space(10.0);
            let clip_active = active_clip
                .as_ref()
                .is_some_and(|clip| clip.times_s.len() >= 2);
            let has_frames = !self.frames.is_empty() || clip_active;
            if icon_button(
                ui,
                if self.playing { "pause" } else { "play" },
                if self.playing {
                    "Pause timeline"
                } else {
                    "Play timeline"
                },
                self.playing,
                self.frames.len() > 1 || clip_active,
            )
            .clicked()
            {
                self.timeline_toggle_play();
            }
            if icon_button(
                ui,
                "skip-back",
                "Previous frame",
                false,
                self.frames.len() > 1 || clip_active,
            )
            .clicked()
            {
                if let Some(clip) = active_clip.as_ref().filter(|clip| clip.times_s.len() >= 2) {
                    let index = clip
                        .times_s
                        .iter()
                        .position(|&t| t >= self.motion_time_s - 1e-6)
                        .unwrap_or(clip.times_s.len() - 1)
                        .saturating_sub(1);
                    self.motion_time_s = clip.times_s[index];
                    self.playing = false;
                } else if !self.frames.is_empty() {
                    self.timeline_step(-1);
                }
            }
            if icon_button(
                ui,
                "skip-forward",
                "Next frame",
                false,
                self.frames.len() > 1 || clip_active,
            )
            .clicked()
            {
                if let Some(clip) = active_clip.as_ref().filter(|clip| clip.times_s.len() >= 2) {
                    let index = clip
                        .times_s
                        .iter()
                        .position(|&t| t > self.motion_time_s + 1e-6)
                        .unwrap_or(clip.times_s.len() - 1);
                    self.motion_time_s = clip.times_s[index];
                    self.playing = false;
                } else if !self.frames.is_empty() {
                    self.timeline_step(1);
                }
            }
            if icon_button(
                ui,
                "rotate-ccw",
                "Loop playback",
                self.loop_playback,
                true,
            )
            .clicked()
            {
                self.timeline_toggle_loop();
            }
            if action_button(
                ui,
                "clock",
                &format!("{:.1}x", self.playback_speed),
                false,
                true,
            )
            .on_hover_text("Playback speed (click to cycle 0.5x, 1x, 2x)")
            .clicked()
            {
                self.timeline_cycle_speed();
            }
            let label = if let Some(clip) = active_clip.as_ref().filter(|clip| clip.times_s.len() >= 2) {
                let first = clip.times_s.first().copied().unwrap_or(0.0);
                let last = clip.times_s.last().copied().unwrap_or(0.0);
                let duration = (last - first).max(1e-6);
                let t = self.motion_time_s.clamp(0.0, duration);
                format!(
                    "{}  |  {:.2}/{:.2} s  |  {} keys",
                    clip.name,
                    t,
                    duration,
                    clip.times_s.len()
                )
            } else if has_frames {
                let frame = &self.frames[self.current_frame.min(self.frames.len() - 1)];
                format!(
                    "Frame {} / {}  |  {:.2} s",
                    self.current_frame + 1,
                    self.frames.len(),
                    frame.simulated_time_s
                )
            } else if self.sim_running() {
                format!("Solving... {} frames", self.frames.len())
            } else {
                "No simulation".to_owned()
            };
            let cue_label = if markers.is_empty() {
                label.clone()
            } else {
                format!("{label}  |  {} cues", markers.len())
            };
            let label_galley = ui.painter().layout_no_wrap(
                cue_label.clone(),
                FontId::new(11.0, FontFamily::Monospace),
                muted(),
            );
            let label_w = label_galley.size().x + 16.0;
            let remaining = (ui.available_width() - label_w - 10.0).max(40.0);
            let (track_rect, response) = ui.allocate_exact_size(
                Vec2::new(remaining, timeline_height()),
                Sense::click_and_drag(),
            );
            let painter = ui.painter();
            let line_y = track_rect.center().y;
            let line_rect = Rect::from_min_max(
                Pos2::new(track_rect.left() + 8.0, line_y - 2.0),
                Pos2::new(track_rect.right() - 8.0, line_y + 2.0),
            );
            painter.rect_filled(line_rect, CornerRadius::same(2), surface_3());
            let count = self.frames.len();
            if clip_active || count > 1 || !markers.is_empty() {
                for &(step, release) in if clip_active { &[][..] } else { &markers[..] } {
                    if step <= max_step {
                        let x = line_rect.left()
                            + (step as f32 / max_step as f32) * line_rect.width();
                        let color = if release { warning() } else { success() };
                        painter.line_segment(
                            [
                                Pos2::new(x, line_y - 10.0),
                                Pos2::new(x, line_y + 10.0),
                            ],
                            Stroke::new(1.5_f32, color),
                        );
                        painter.circle_filled(Pos2::new(x, line_y - 10.0), 2.5, color);
                    }
                }
            }
            if clip_active {
                let duration = active_clip
                    .as_ref()
                    .map(|clip| {
                        (clip.times_s.last().copied().unwrap_or(0.0)
                            - clip.times_s.first().copied().unwrap_or(0.0))
                        .max(1e-6)
                    })
                    .unwrap_or(1.0);
                let frac = (self.motion_time_s / duration).clamp(0.0, 1.0) as f32;
                let knob_x = line_rect.left() + frac * line_rect.width();
                let filled = Rect::from_min_max(
                    line_rect.min,
                    Pos2::new(knob_x.max(line_rect.left() + 2.0), line_rect.max.y),
                );
                painter.rect_filled(filled, CornerRadius::same(2), brand());
                painter.circle_filled(Pos2::new(knob_x, line_y), 7.0, brand());
                painter.circle_stroke(Pos2::new(knob_x, line_y), 7.0, Stroke::new(2.0_f32, bg()));
                if response.dragged() || response.clicked() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let frac = ((pos.x - line_rect.left()) / line_rect.width()).clamp(0.0, 1.0);
                        self.motion_time_s = frac as f64 * duration;
                        self.playing = false;
                        self.viewport_dirty = true;
                    }
                }
            } else if count > 1 {
                let frac = self.current_frame as f32 / (count - 1) as f32;
                let knob_x = line_rect.left() + frac * line_rect.width();
                let filled = Rect::from_min_max(
                    line_rect.min,
                    Pos2::new(knob_x.max(line_rect.left() + 2.0), line_rect.max.y),
                );
                painter.rect_filled(filled, CornerRadius::same(2), brand());
                painter.circle_filled(Pos2::new(knob_x, line_y), 7.0, brand());
                painter.circle_stroke(Pos2::new(knob_x, line_y), 7.0, Stroke::new(2.0_f32, bg()));
                if response.dragged() || response.clicked() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let frac = ((pos.x - line_rect.left()) / line_rect.width()).clamp(0.0, 1.0);
                        self.current_frame = (frac * (count - 1) as f32).round() as usize;
                        self.playing = false;
                        self.viewport_dirty = true;
                    }
                }
            } else if self.sim_running() {
                painter.rect_filled(
                    Rect::from_min_max(
                        line_rect.min,
                        Pos2::new(line_rect.left() + 26.0, line_rect.max.y),
                    ),
                    CornerRadius::same(2),
                    warning(),
                );
            }
            ui.add_space(8.0);
            ui.label(
                RichText::new(cue_label)
                    .font(FontId::new(11.0, FontFamily::Monospace))
                    .color(muted()),
            )
            .on_hover_text(
                "Timeline cues: green ticks are sewing starts, amber ticks are seam, pin, and tack releases.",
            );
        });
    }

    // ------------------------------------------------------------------ 2D multi-select and rotation
    fn selection_frame(&self) -> Option<(PVec2, PVec2)> {
        let centre = crate::selection::selection_centre(&self.pattern, &self.selection)?;
        let (min, max) = crate::selection::selection_bbox(&self.pattern, &self.selection)?;
        Some((centre, max - min))
    }

    /// Screen position of the selection centre handle and the rotation knob 44 px above it.
    fn selection_handle_screen(&self, rect: Rect) -> Option<(Pos2, Pos2, PVec2)> {
        let (centre, _) = self.selection_frame()?;
        let cs = self.world_to_screen(rect, centre);
        Some((cs, Pos2::new(cs.x, cs.y - SELECTION_KNOB_OFFSET_PX), centre))
    }

    /// Toggle one item in or out of the 2D selection.
    fn toggle_selection_item(&mut self, item: SelectionItem) {
        if let Some(index) = self.selection.iter().position(|it| *it == item) {
            self.selection.remove(index);
        } else {
            self.selection.push(item);
        }
    }

    /// Nearest selectable item under a screen point: outline point, dart, trim, buttonhole,
    /// or the topmost piece under the pointer.
    fn hit_selection_item(&self, pos: Pos2) -> Option<SelectionItem> {
        let rect = self.last_rect();
        let mut best: Option<(f32, SelectionItem)> = None;
        let consider =
            |screen: Pos2, item: SelectionItem, best: &mut Option<(f32, SelectionItem)>| {
                let d = screen.distance(pos);
                if d <= SELECTION_ITEM_RADIUS_PX && best.as_ref().is_none_or(|b| d < b.0) {
                    *best = Some((d, item));
                }
            };
        for piece in &self.pattern.pieces {
            consider(
                self.world_to_screen(rect, piece.outline.start),
                SelectionItem::Point {
                    piece: piece.id.clone(),
                    segment: None,
                    field: PointField::Start,
                },
                &mut best,
            );
            for segment in &piece.outline.segments {
                consider(
                    self.world_to_screen(rect, segment.geometry.to()),
                    SelectionItem::Point {
                        piece: piece.id.clone(),
                        segment: Some(segment.id.clone()),
                        field: PointField::To,
                    },
                    &mut best,
                );
                if let SegmentGeometry::Cubic { c1, c2, .. } = &segment.geometry {
                    for (field, point) in [(PointField::C1, *c1), (PointField::C2, *c2)] {
                        consider(
                            self.world_to_screen(rect, point),
                            SelectionItem::Point {
                                piece: piece.id.clone(),
                                segment: Some(segment.id.clone()),
                                field,
                            },
                            &mut best,
                        );
                    }
                }
            }
            for line in &piece.internal_lines {
                if let Some(dart) = line.dart {
                    let mouth = PVec2::new(
                        (dart.leg_a.x + dart.leg_b.x) * 0.5,
                        (dart.leg_a.y + dart.leg_b.y) * 0.5,
                    );
                    for point in [dart.apex, mouth] {
                        consider(
                            self.world_to_screen(rect, point),
                            SelectionItem::Dart {
                                piece: piece.id.clone(),
                                line: line.id.clone(),
                            },
                            &mut best,
                        );
                    }
                }
            }
        }
        for trim in &self.pattern.trims {
            if let Some(c) = crate::selection::trim_center(&self.pattern, &trim.id) {
                consider(
                    self.world_to_screen(rect, c),
                    SelectionItem::Trim {
                        trim: trim.id.clone(),
                    },
                    &mut best,
                );
            }
        }
        for hole in &self.pattern.buttonholes {
            if let Some(c) = crate::selection::buttonhole_center(&self.pattern, &hole.id) {
                consider(
                    self.world_to_screen(rect, c),
                    SelectionItem::Buttonhole {
                        buttonhole: hole.id.clone(),
                    },
                    &mut best,
                );
            }
        }
        for pin in &self.pattern.pins {
            if let Some(anchor) = crate::selection::pin_anchor(&self.pattern, pin) {
                consider(
                    self.world_to_screen(rect, anchor),
                    SelectionItem::Pin {
                        pin: pin.id.clone(),
                    },
                    &mut best,
                );
            }
        }
        for tack in &self.pattern.tacks {
            consider(
                self.world_to_screen(rect, tack.at_a),
                SelectionItem::Tack {
                    tack: tack.id.clone(),
                },
                &mut best,
            );
        }
        for pleat in &self.pattern.pleats {
            if let Some(mid) = crate::selection::pleat_center(&self.pattern, &pleat.id) {
                consider(
                    self.world_to_screen(rect, mid),
                    SelectionItem::Pleat {
                        pleat: pleat.id.clone(),
                    },
                    &mut best,
                );
            }
        }
        for rule in &self.pattern.seam_allowances {
            let piece = rule.piece.clone();
            if best.as_ref().is_some_and(|(_, item)| {
                matches!(item, SelectionItem::SeamAllowance { piece: p } if *p == piece)
            }) {
                continue;
            }
            if let Some(anchor) = crate::selection::seam_allowance_anchor(&self.pattern, &piece) {
                consider(
                    self.world_to_screen(rect, anchor),
                    SelectionItem::SeamAllowance { piece },
                    &mut best,
                );
            }
        }
        if let Some((_, item)) = best {
            return Some(item);
        }
        self.hit_piece(self.screen_to_world(rect, pos))
            .map(|index| SelectionItem::Piece {
                piece: self.pattern.pieces[index].id.clone(),
            })
    }

    /// Shift+click: toggle the hit item (or the piece under the pointer) in the selection.
    fn toggle_selection_at(&mut self, pos: Pos2) {
        if let Some(item) = self.hit_selection_item(pos) {
            self.toggle_selection_item(item);
        }
    }

    /// Every selectable item with an anchor point in the pattern, for the rubber-band select.
    fn selection_band_candidates(&self) -> Vec<(PVec2, SelectionItem)> {
        let mut out = Vec::new();
        for piece in &self.pattern.pieces {
            out.push((
                piece.outline.start,
                SelectionItem::Point {
                    piece: piece.id.clone(),
                    segment: None,
                    field: PointField::Start,
                },
            ));
            for segment in &piece.outline.segments {
                out.push((
                    segment.geometry.to(),
                    SelectionItem::Point {
                        piece: piece.id.clone(),
                        segment: Some(segment.id.clone()),
                        field: PointField::To,
                    },
                ));
            }
            for line in &piece.internal_lines {
                if line.dart.is_some() {
                    out.push((
                        polygon_centroid(&sample_path(&line.path, 8)),
                        SelectionItem::Dart {
                            piece: piece.id.clone(),
                            line: line.id.clone(),
                        },
                    ));
                }
            }
            out.push((
                polygon_centroid(&sample_path(&piece.outline, 12)),
                SelectionItem::Piece {
                    piece: piece.id.clone(),
                },
            ));
        }
        for trim in &self.pattern.trims {
            if let Some(c) = crate::selection::trim_center(&self.pattern, &trim.id) {
                out.push((
                    c,
                    SelectionItem::Trim {
                        trim: trim.id.clone(),
                    },
                ));
            }
        }
        for hole in &self.pattern.buttonholes {
            if let Some(c) = crate::selection::buttonhole_center(&self.pattern, &hole.id) {
                out.push((
                    c,
                    SelectionItem::Buttonhole {
                        buttonhole: hole.id.clone(),
                    },
                ));
            }
        }
        for pin in &self.pattern.pins {
            if let Some(anchor) = crate::selection::pin_anchor(&self.pattern, pin) {
                out.push((
                    anchor,
                    SelectionItem::Pin {
                        pin: pin.id.clone(),
                    },
                ));
            }
        }
        for tack in &self.pattern.tacks {
            out.push((
                tack.at_a,
                SelectionItem::Tack {
                    tack: tack.id.clone(),
                },
            ));
        }
        for pleat in &self.pattern.pleats {
            if let Some(mid) = crate::selection::pleat_center(&self.pattern, &pleat.id) {
                out.push((
                    mid,
                    SelectionItem::Pleat {
                        pleat: pleat.id.clone(),
                    },
                ));
            }
        }
        for rule in &self.pattern.seam_allowances {
            let piece = rule.piece.clone();
            let item = SelectionItem::SeamAllowance {
                piece: piece.clone(),
            };
            if out.iter().any(|(_, existing)| *existing == item) {
                continue;
            }
            if let Some(anchor) = crate::selection::seam_allowance_anchor(&self.pattern, &piece) {
                out.push((anchor, item));
            }
        }
        out
    }

    /// Finish the rubber-band select: items whose anchor is inside the screen rectangle are
    /// selected (added to the current selection when Shift was held at pointer-down).
    fn finish_band_select(&mut self, start: Pos2, end: Pos2) {
        let additive = self.band_additive;
        self.band_additive = false;
        if (end.x - start.x).abs() < 4.0 && (end.y - start.y).abs() < 4.0 {
            return;
        }
        let rect = self.last_rect();
        let a = self.screen_to_world(rect, start);
        let b = self.screen_to_world(rect, end);
        let min_x = a.x.min(b.x);
        let max_x = a.x.max(b.x);
        let min_y = a.y.min(b.y);
        let max_y = a.y.max(b.y);
        if !additive {
            self.selection.clear();
        }
        for (world, item) in self.selection_band_candidates() {
            if world.x >= min_x
                && world.x <= max_x
                && world.y >= min_y
                && world.y <= max_y
                && !self.selection.contains(&item)
            {
                self.selection.push(item);
            }
        }
        self.status_message = format!(
            "Selected {} items with the selection box",
            self.selection.len()
        );
    }

    /// Start a selection drag when the pointer is on the rotation knob or the centre handle.
    fn begin_selection_drag(&mut self, pos: Pos2) -> bool {
        if self.selection.is_empty() {
            return false;
        }
        let rect = self.last_rect();
        let Some((centre_screen, knob_screen, pivot)) = self.selection_handle_screen(rect) else {
            return false;
        };
        let world = self.screen_to_world(rect, pos);
        let rotate = pos.distance(knob_screen) <= SELECTION_KNOB_RADIUS_PX;
        let translate = pos.distance(centre_screen) <= SELECTION_CENTRE_RADIUS_PX;
        if !rotate && !translate {
            return false;
        }
        let start_angle = (world.y - pivot.y).atan2(world.x - pivot.x);
        self.sel_drag = Some(SelDrag {
            kind: if rotate {
                SelDragKind::Rotate
            } else {
                SelDragKind::Move
            },
            pivot,
            start_world: world,
            start_angle,
            translation: PVec2::zero(),
            rotation_deg: 0.0,
            before: self.pattern.clone(),
        });
        self.drag_point = None;
        self.drag_handle = None;
        self.drag_before = None;
        self.selected_sewing = None;
        self.status_message = if rotate {
            "Rotating selection".to_owned()
        } else {
            "Moving selection".to_owned()
        };
        true
    }

    /// One drag frame: re-apply one `transform_selection` edit to the pointer-down pattern.
    fn update_selection_drag(&mut self, pos: Pos2) {
        let Some(drag) = self.sel_drag.as_ref() else {
            return;
        };
        let kind = drag.kind;
        let pivot = drag.pivot;
        let start_world = drag.start_world;
        let start_angle = drag.start_angle;
        let before = drag.before.clone();
        let rect = self.last_rect();
        let world = self.screen_to_world(rect, pos);
        let (translation, rotation_deg) = match kind {
            SelDragKind::Move => (
                PVec2::new(world.x - start_world.x, world.y - start_world.y),
                0.0,
            ),
            SelDragKind::Rotate => {
                let angle = (world.y - pivot.y).atan2(world.x - pivot.x);
                (PVec2::zero(), (angle - start_angle).to_degrees())
            }
        };
        let mut candidate = before.clone();
        let transform = SelectionTransform {
            pivot,
            translation,
            rotation_deg,
        };
        match transform_selection(&mut candidate, &self.selection, &transform) {
            Ok(_) => {
                self.pattern = candidate;
                if let Some(drag) = self.sel_drag.as_mut() {
                    drag.translation = translation;
                    drag.rotation_deg = rotation_deg;
                }
                self.sim_stale = self.result.is_some();
                self.status_message = match kind {
                    SelDragKind::Move => format!(
                        "Moving {} selected items by ({:.1}, {:.1}) mm",
                        self.selection.len(),
                        translation.x,
                        translation.y
                    ),
                    SelDragKind::Rotate => format!(
                        "Rotating {} selected items by {:.2} deg around ({:.1}, {:.1}) mm",
                        self.selection.len(),
                        rotation_deg,
                        pivot.x,
                        pivot.y
                    ),
                };
            }
            Err(err) => {
                self.pattern = before;
                if let Some(drag) = self.sel_drag.as_mut() {
                    drag.translation = PVec2::zero();
                    drag.rotation_deg = 0.0;
                }
                self.status_message = format!("Edit rejected: {err}");
            }
        }
    }

    /// Release: one undo step for the whole selection move or rotation.
    fn finish_selection_drag(&mut self) {
        let Some(drag) = self.sel_drag.take() else {
            return;
        };
        if self.pattern == drag.before {
            return;
        }
        let message = match drag.kind {
            SelDragKind::Move => format!(
                "Moved {} selected items by ({:.2}, {:.2}) mm around ({:.1}, {:.1}) mm in one edit",
                self.selection.len(),
                drag.translation.x,
                drag.translation.y,
                drag.pivot.x,
                drag.pivot.y
            ),
            SelDragKind::Rotate => format!(
                "Rotated {} selected items by {:.2} deg around ({:.1}, {:.1}) mm in one edit",
                self.selection.len(),
                drag.rotation_deg,
                drag.pivot.x,
                drag.pivot.y
            ),
        };
        self.selected_vertex = None;
        self.on_pattern_edited(&message);
    }

    /// Delete every selected item as one validated edit and one undo step.
    fn delete_selected(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let before = self.pattern.clone();
        match delete_selection(&mut self.pattern, &self.selection) {
            Ok(removed) => {
                self.selection.clear();
                self.selected_vertex = None;
                self.selected_piece = self
                    .selected_piece
                    .map(|i| i.min(self.pattern.pieces.len().saturating_sub(1)));
                self.on_pattern_edited(&format!("Deleted {removed} selected items in one edit"));
            }
            Err(err) => {
                self.pattern = before;
                self.status_message = format!("Delete rejected: {err}");
            }
        }
    }

    /// Drop selection items that no longer exist (after undo, redo or a pattern replacement).
    fn retain_valid_selection(&mut self) {
        let pattern = &self.pattern;
        self.selection
            .retain(|item| crate::selection::item_still_exists(pattern, item));
    }

    fn draw_selection(&self, painter: &egui::Painter, rect: Rect) {
        if self.selection.is_empty() {
            return;
        }
        for item in &self.selection {
            for point in crate::selection::item_points(&self.pattern, item) {
                let p = self.world_to_screen(rect, point);
                painter.circle_stroke(p, 7.5, Stroke::new(2.0_f32, info()));
            }
        }
        if let Some((centre_screen, knob_screen, _)) = self.selection_handle_screen(rect) {
            painter.line_segment(
                [centre_screen, knob_screen],
                Stroke::new(1.4_f32, alpha(info(), 200)),
            );
            painter.rect_filled(
                Rect::from_center_size(centre_screen, Vec2::splat(9.0)),
                CornerRadius::same(2),
                info(),
            );
            painter.circle_filled(knob_screen, 7.0, surface_3());
            painter.circle_stroke(knob_screen, 7.0, Stroke::new(2.0_f32, info()));
            let a0 = -std::f32::consts::FRAC_PI_2 + 0.5;
            let a1 = a0 + 4.2;
            let pts: Vec<Pos2> = (0..13)
                .map(|i| {
                    let a = a0 + (a1 - a0) * i as f32 / 12.0;
                    Pos2::new(knob_screen.x + a.cos() * 3.4, knob_screen.y + a.sin() * 3.4)
                })
                .collect();
            painter.add(Shape::line(pts, Stroke::new(1.4_f32, info())));
        }
    }

    fn draw_2d(&mut self, ui: &mut Ui, size: Vec2) {
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        self.canvas_rect = rect;
        if !self.view.initialized {
            self.fit_view(rect);
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, bg());
        self.draw_grid(&painter, rect);
        self.draw_rulers(&painter, rect);
        self.draw_pattern(&painter, rect);
        self.draw_selection(&painter, rect);
        if let Some((start, end)) = self.band_select {
            let band = Rect::from_two_pos(start, end);
            painter.rect_filled(band, 0.0, alpha(info(), 28));
            painter.rect_stroke(band, 0.0, Stroke::new(1.2_f32, info()), StrokeKind::Inside);
        }
        self.draw_seam_hints(&painter, rect);
        self.draw_tack_pleat_handles(&painter, rect);
        self.draw_canvas_chrome(&painter, rect);
        self.handle_canvas_input(ui, rect, &response);
    }

    fn fit_view(&mut self, rect: Rect) {
        let mut min = PVec2::new(f64::INFINITY, f64::INFINITY);
        let mut max = PVec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for piece in &self.pattern.pieces {
            for point in sample_path(&piece.outline, 12) {
                min.x = min.x.min(point.x);
                min.y = min.y.min(point.y);
                max.x = max.x.max(point.x);
                max.y = max.y.max(point.y);
            }
        }
        if !min.is_finite() || !max.is_finite() {
            self.view.center = PVec2::zero();
            self.view.zoom = 0.4;
        } else {
            self.view.center = PVec2::new((min.x + max.x) * 0.5, (min.y + max.y) * 0.5);
            let w = (max.x - min.x).max(1.0);
            let h = (max.y - min.y).max(1.0);
            let avail_w = (rect.width() - 92.0).max(80.0) as f64;
            let band = callout_band_height() as f64;
            let avail_h = (rect.height() - 92.0 - band as f32).max(80.0) as f64;
            self.view.zoom = (avail_w / w).min(avail_h / h).clamp(0.03, 3.0) as f32;
            // Keep the reserved callout band clear above the pieces.
            self.view.center.y = (min.y + max.y) * 0.5 + band * 0.5 / self.view.zoom as f64;
        }
        self.view.initialized = true;
    }

    fn world_to_screen(&self, rect: Rect, p: PVec2) -> Pos2 {
        let c = rect.center();
        Pos2::new(
            c.x + ((p.x - self.view.center.x) as f32) * self.view.zoom,
            c.y - ((p.y - self.view.center.y) as f32) * self.view.zoom,
        )
    }

    fn screen_to_world(&self, rect: Rect, p: Pos2) -> PVec2 {
        let c = rect.center();
        PVec2::new(
            self.view.center.x + (p.x - c.x) as f64 / self.view.zoom as f64,
            self.view.center.y - (p.y - c.y) as f64 / self.view.zoom as f64,
        )
    }

    fn grid_step(&self) -> f64 {
        let zoom = self.view.zoom as f64;
        let target_px = 90.0_f64;
        let raw = target_px / zoom;
        let pow = 10.0_f64.powf(raw.log10().floor());
        if raw / pow < 2.0 {
            2.0 * pow
        } else if raw / pow < 5.0 {
            5.0 * pow
        } else {
            10.0 * pow
        }
    }

    fn draw_rulers(&self, painter: &egui::Painter, rect: Rect) {
        let step = self.grid_step();
        let top_h = 18.0_f32;
        let left_w = 36.0_f32;
        let strip = alpha(bg(), 232);
        let top = Rect::from_min_size(rect.min, Vec2::new(rect.width(), top_h));
        let left = Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + top_h),
            Vec2::new(left_w, rect.height() - top_h),
        );
        painter.rect_filled(top, 0.0, strip);
        painter.rect_filled(left, 0.0, strip);
        painter.line_segment(
            [
                Pos2::new(rect.left(), rect.top() + top_h),
                Pos2::new(rect.right(), rect.top() + top_h),
            ],
            Stroke::new(1.0_f32, alpha(line_strong(), 180)),
        );
        painter.line_segment(
            [
                Pos2::new(rect.left() + left_w, rect.top() + top_h),
                Pos2::new(rect.left() + left_w, rect.bottom()),
            ],
            Stroke::new(1.0_f32, alpha(line_strong(), 180)),
        );
        let min_world = self.screen_to_world(rect, rect.left_bottom());
        let max_world = self.screen_to_world(rect, rect.right_top());
        let label_every = if step * self.view.zoom as f64 >= 44.0 {
            1
        } else {
            2
        };
        let start_x = (min_world.x / step).floor() * step;
        let mut x = start_x;
        let mut index = 0_i64;
        while x <= max_world.x {
            let sx = self.world_to_screen(rect, PVec2::new(x, 0.0)).x;
            if sx >= rect.left() + left_w {
                painter.line_segment(
                    [
                        Pos2::new(sx, rect.top() + top_h - 5.0),
                        Pos2::new(sx, rect.top() + top_h),
                    ],
                    Stroke::new(1.0_f32, alpha(muted(), 200)),
                );
                if index.rem_euclid(label_every) == 0 {
                    painter.text(
                        Pos2::new(sx + 3.0, rect.top() + 2.0),
                        Align2::LEFT_TOP,
                        format!("{x:.0}"),
                        FontId::new(11.0, FontFamily::Monospace),
                        alpha(muted(), 220),
                    );
                }
            }
            x += step;
            index += 1;
        }
        let start_y = (min_world.y / step).floor() * step;
        let mut y = start_y;
        let mut index = 0_i64;
        while y <= max_world.y {
            let sy = self.world_to_screen(rect, PVec2::new(0.0, y)).y;
            if sy >= rect.top() + top_h {
                painter.line_segment(
                    [
                        Pos2::new(rect.left() + left_w - 5.0, sy),
                        Pos2::new(rect.left() + left_w, sy),
                    ],
                    Stroke::new(1.0_f32, alpha(muted(), 200)),
                );
                if index.rem_euclid(label_every) == 0 {
                    painter.text(
                        Pos2::new(rect.left() + 2.0, sy - 2.0),
                        Align2::LEFT_BOTTOM,
                        format!("{y:.0}"),
                        FontId::new(11.0, FontFamily::Monospace),
                        alpha(muted(), 220),
                    );
                }
            }
            y += step;
            index += 1;
        }
        painter.text(
            Pos2::new(rect.left() + left_w - 4.0, rect.top() + 2.0),
            Align2::RIGHT_TOP,
            "mm",
            FontId::new(11.0, FontFamily::Monospace),
            alpha(faint(), 230),
        );
    }

    fn draw_grid(&self, painter: &egui::Painter, rect: Rect) {
        let step = self.grid_step();
        let min_world = self.screen_to_world(rect, rect.left_bottom());
        let max_world = self.screen_to_world(rect, rect.right_top());
        let start_x = (min_world.x / step).floor() * step;
        let mut x = start_x;
        while x <= max_world.x {
            let sx = self.world_to_screen(rect, PVec2::new(x, 0.0)).x;
            let is_zero = x.abs() < step * 0.01;
            let color = if is_zero {
                alpha(line_strong(), 120)
            } else {
                alpha(line(), 90)
            };
            painter.line_segment(
                [Pos2::new(sx, rect.top()), Pos2::new(sx, rect.bottom())],
                Stroke::new(1.0_f32, color),
            );
            x += step;
        }
        let start_y = (min_world.y / step).floor() * step;
        let mut y = start_y;
        while y <= max_world.y {
            let sy = self.world_to_screen(rect, PVec2::new(0.0, y)).y;
            let is_zero = y.abs() < step * 0.01;
            let color = if is_zero {
                alpha(line_strong(), 120)
            } else {
                alpha(line(), 90)
            };
            painter.line_segment(
                [Pos2::new(rect.left(), sy), Pos2::new(rect.right(), sy)],
                Stroke::new(1.0_f32, color),
            );
            y += step;
        }
    }

    fn draw_pattern(&self, painter: &egui::Painter, rect: Rect) {
        // Highlighted sewing seams first, under the outlines.
        if let Some(index) = self.selected_sewing {
            if let Some(rel) = self.pattern.sewing.get(index) {
                for seam_ref in [&rel.a, &rel.b] {
                    if let Some(piece_idx) = self
                        .pattern
                        .pieces
                        .iter()
                        .position(|piece| piece.id == seam_ref.piece)
                    {
                        draw_seam(
                            painter,
                            self,
                            rect,
                            &self.pattern,
                            piece_idx,
                            &seam_ref.seam,
                            info(),
                            3.4,
                        );
                    }
                }
            }
        }
        for (index, piece) in self.pattern.pieces.iter().enumerate() {
            let poly = sample_path(&piece.outline, 20);
            let screen: Vec<Pos2> = poly
                .iter()
                .map(|&p| self.world_to_screen(rect, p))
                .collect();
            if screen.len() >= 3 {
                // Use an opaque premixed fill: egui fills closed paths as triangle fans, so a
                // translucent fill would show overlapping fan triangles on concave pieces.
                let selected_fill = self.selected_piece == Some(index);
                let fill = mix_color(
                    bg(),
                    piece_color(index),
                    if selected_fill { 0.30 } else { 0.20 },
                );
                painter.add(Shape::convex_polygon(screen.clone(), fill, Stroke::NONE));
            }
            // Seam lines on this piece.
            for seam in &piece.seam_lines {
                draw_seam(
                    painter,
                    self,
                    rect,
                    &self.pattern,
                    index,
                    &seam.id,
                    alpha(warning(), 210),
                    2.0,
                );
            }
            // Pin markers on this piece.
            for pin in self.pattern.pins.iter().filter(|pin| pin.piece == piece.id) {
                let points: Vec<PVec2> = match &pin.target {
                    PinTarget::Seam { seam } => seam_points(&self.pattern, index, seam),
                    PinTarget::Point { at } => vec![*at],
                };
                for point in points {
                    let pos = self.world_to_screen(rect, point);
                    painter.circle_filled(pos, 2.8, success());
                }
            }
            // Internal lines.
            for line in &piece.internal_lines {
                let pts: Vec<Pos2> = sample_path(&line.path, 16)
                    .iter()
                    .map(|&p| self.world_to_screen(rect, p))
                    .collect();
                let (color, width) = match line.kind {
                    InternalLineKind::Grainline => (faint(), 1.2_f32),
                    InternalLineKind::Dart => (warning(), 1.6_f32),
                    InternalLineKind::Guide => (info(), 1.4_f32),
                    InternalLineKind::Hole => (danger(), 1.6_f32),
                };
                if let Some(dart) = line.dart {
                    let apex = self.world_to_screen(rect, dart.apex);
                    let leg_a = self.world_to_screen(rect, dart.leg_a);
                    let leg_b = self.world_to_screen(rect, dart.leg_b);
                    painter.line_segment([apex, leg_a], Stroke::new(1.8_f32, color));
                    painter.line_segment([apex, leg_b], Stroke::new(1.8_f32, color));
                    painter.line_segment([leg_a, leg_b], Stroke::new(1.0_f32, alpha(color, 150)));
                }
                stroke_polyline_dashed(
                    painter,
                    &pts,
                    Stroke::new(width, color),
                    line.kind == InternalLineKind::Grainline || line.kind == InternalLineKind::Dart,
                );
            }
            // Seam allowance outline and notch marks.
            let allowances = effective_allowances(&self.pattern, piece);
            if allowances.iter().any(|&mm| mm > 0.0) {
                if let Ok(offset) = offset_piece_outline(piece, &allowances, 0.5) {
                    if offset.has_offset && offset.ring.len() >= 2 {
                        let mut pts: Vec<Pos2> = offset
                            .ring
                            .iter()
                            .map(|&point| self.world_to_screen(rect, point))
                            .collect();
                        pts.push(pts[0]);
                        stroke_polyline_dashed(
                            painter,
                            &pts,
                            Stroke::new(1.4_f32, alpha(info(), 230)),
                            true,
                        );
                    }
                }
            }
            for geometry in self
                .pattern
                .notches
                .iter()
                .filter(|notch| notch.piece == piece.id)
                .filter_map(|notch| notch_geometry(piece, notch, 0.5))
            {
                for (a, b) in &geometry.lines {
                    painter.line_segment(
                        [
                            self.world_to_screen(rect, *a),
                            self.world_to_screen(rect, *b),
                        ],
                        Stroke::new(2.2_f32, danger()),
                    );
                }
                let dot = self.world_to_screen(rect, geometry.point);
                painter.circle_filled(dot, 3.6, danger());
                if let Some(label) = &geometry.notch.label {
                    painter.text(
                        dot + Vec2::new(6.0, -10.0),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::new(10.5, FontFamily::Monospace),
                        danger(),
                    );
                }
            }
            // Outline.
            let selected = self.selected_piece == Some(index);
            let piece_issues: Vec<&ValidationIssue> = self
                .validation_issues
                .iter()
                .chain(self.validation_issue.iter())
                .filter(|issue| issue.piece_id.as_deref() == Some(piece.id.as_str()))
                .collect();
            let outline_color = if !piece_issues.is_empty() {
                danger()
            } else if selected {
                brand()
            } else {
                line_strong()
            };
            let outline_width = if !piece_issues.is_empty() {
                2.8_f32
            } else if selected {
                2.0_f32
            } else {
                1.4_f32
            };
            if screen.len() >= 2 {
                painter.add(Shape::line(
                    screen,
                    Stroke::new(outline_width, outline_color),
                ));
            }
            for issue in &piece_issues {
                let Some(segment_id) = issue.segment_id.as_deref() else {
                    continue;
                };
                let Some(segment_index) = piece.outline.segment_index(segment_id) else {
                    continue;
                };
                let start = piece
                    .outline
                    .segment_start(segment_index)
                    .unwrap_or(piece.outline.start);
                let pts: Vec<Pos2> =
                    sample_segment(&piece.outline.segments[segment_index], start, 24)
                        .iter()
                        .map(|&point| self.world_to_screen(rect, point))
                        .collect();
                if pts.len() >= 2 {
                    let span = pts
                        .iter()
                        .map(|p| p.distance(pts[0]))
                        .fold(0.0_f32, f32::max);
                    if span < 3.0 {
                        // A zero-length segment has no line to draw: mark its point with a ring.
                        painter.circle_stroke(pts[0], 11.0, Stroke::new(2.6_f32, danger()));
                        draw_icon(
                            painter,
                            Rect::from_center_size(
                                pts[0] + Vec2::new(0.0, -20.0),
                                Vec2::splat(18.0),
                            ),
                            "triangle-alert",
                            danger(),
                            2.0,
                        );
                    } else {
                        painter.add(Shape::line(pts.clone(), Stroke::new(4.2_f32, danger())));
                        let mid = pts[pts.len() / 2];
                        draw_icon(
                            painter,
                            Rect::from_center_size(mid + Vec2::new(0.0, -14.0), Vec2::splat(18.0)),
                            "triangle-alert",
                            danger(),
                            2.0,
                        );
                    }
                }
            }
            // Piece name near centroid.
            if poly.len() >= 3 {
                let centroid = polygon_centroid(&poly);
                let pos = self.world_to_screen(rect, centroid);
                painter.text(
                    pos + Vec2::new(0.0, 18.0),
                    Align2::CENTER_CENTER,
                    &piece.id,
                    FontId::new(11.0, FontFamily::Monospace),
                    alpha(muted(), 190),
                );
            }
            // Vertices.
            let start_sel = self
                .selected_vertex
                .as_ref()
                .is_some_and(|v| v.piece == index && v.field == PointField::Start);
            let start_pos = self.world_to_screen(rect, piece.outline.start);
            painter.circle_filled(
                start_pos,
                if start_sel { 5.0 } else { 3.5 },
                if start_sel { info() } else { brand() },
            );
            for segment in &piece.outline.segments {
                let end = segment.geometry.to();
                let sel = self.selected_vertex.as_ref().is_some_and(|v| {
                    v.piece == index
                        && v.field == PointField::To
                        && v.segment.as_deref() == Some(segment.id.as_str())
                });
                let pos = self.world_to_screen(rect, end);
                if sel {
                    painter.circle_stroke(pos, 7.5, Stroke::new(1.5_f32, info()));
                }
                painter.circle_filled(
                    pos,
                    if sel { 4.6 } else { 3.2 },
                    if sel { brand() } else { alpha(text(), 210) },
                );
            }
            // Cubic control handles for the selected outlet segment.
            if selected {
                let active_segment = self
                    .selected_vertex
                    .as_ref()
                    .filter(|v| v.piece == index)
                    .and_then(|v| v.segment.as_deref());
                for segment in &piece.outline.segments {
                    if active_segment != Some(segment.id.as_str()) {
                        continue;
                    }
                    if let SegmentGeometry::Cubic { c1, c2, .. } = &segment.geometry {
                        let start = piece
                            .outline
                            .segment_start(piece.outline.segment_index(&segment.id).unwrap_or(0))
                            .unwrap_or(piece.outline.start);
                        let p0 = self.world_to_screen(rect, start);
                        let p1 = self.world_to_screen(rect, *c1);
                        let p2 = self.world_to_screen(rect, *c2);
                        let p3 = self.world_to_screen(rect, segment.geometry.to());
                        let handle_color = alpha(info(), 120);
                        painter.line_segment([p0, p1], Stroke::new(1.0_f32, handle_color));
                        painter.line_segment([p3, p2], Stroke::new(1.0_f32, handle_color));
                        painter.rect_filled(
                            Rect::from_center_size(p1, Vec2::splat(4.5)),
                            CornerRadius::same(2),
                            alpha(info(), 190),
                        );
                        painter.rect_filled(
                            Rect::from_center_size(p2, Vec2::splat(4.5)),
                            CornerRadius::same(2),
                            alpha(info(), 190),
                        );
                    }
                }
            }
        }
        if let (Some(start), Some(end)) = (self.line_drag_start, self.line_drag_preview) {
            let color = match self.tool {
                Tool::Dart => warning(),
                Tool::Grainline => faint(),
                _ => info(),
            };
            painter.line_segment(
                [
                    self.world_to_screen(rect, start),
                    self.world_to_screen(rect, end),
                ],
                Stroke::new(1.8_f32, color),
            );
        }
    }

    fn draw_seam_hints(&self, painter: &egui::Painter, rect: Rect) {
        if rect.width() < 700.0 {
            return;
        }
        let report = seam_length_report(&self.pattern, 2.0);
        if report.is_empty() {
            return;
        }
        let font = FontId::new(TEXT_MICRO, FontFamily::Monospace);
        let mut items: Vec<crate::primitives::CalloutItem> = Vec::new();
        for item in &report {
            let color = if item.over_tolerance {
                warning()
            } else {
                success()
            };
            let mut anchor: Option<Pos2> = None;
            for seam_ref in [&item.a, &item.b] {
                if let Some(piece_idx) = self
                    .pattern
                    .pieces
                    .iter()
                    .position(|piece| piece.id == seam_ref.piece)
                {
                    draw_seam(
                        painter,
                        self,
                        rect,
                        &self.pattern,
                        piece_idx,
                        &seam_ref.seam,
                        color,
                        2.6,
                    );
                    if anchor.is_none() {
                        let pts = seam_points(&self.pattern, piece_idx, &seam_ref.seam);
                        if !pts.is_empty() {
                            let mid = pts[pts.len() / 2];
                            anchor = Some(self.world_to_screen(rect, mid));
                        }
                    }
                }
            }
            if let Some(anchor) = anchor {
                let label = format!(
                    "{}: {:.1} / {:.1} mm  {:+.1} mm ({:+.1}%)",
                    item.id, item.length_a_mm, item.length_b_mm, item.diff_mm, item.diff_percent
                );
                let measured = painter
                    .layout_no_wrap(label.clone(), font.clone(), color)
                    .size();
                items.push(crate::primitives::CalloutItem {
                    anchor,
                    text: label,
                    color,
                    width: measured.x + SPACE_LG,
                    height: measured.y.max(TEXT_MICRO),
                });
            }
        }
        if items.is_empty() {
            return;
        }
        let row_height = items
            .iter()
            .map(|item| item.height + SPACE_XS)
            .fold(SPACE_LG, f32::max);
        let badge_width = painter
            .layout_no_wrap("999 more".to_owned(), font.clone(), muted())
            .size()
            .x
            + SPACE_LG;
        // Reserved band below the rulers and the view chip, above the pieces.
        let band_top = rect.top() + SPACE_XL * 2.0;
        let layout = crate::primitives::layout_callout_band(
            rect,
            &crate::primitives::CalloutBand {
                band_top,
                row_height,
                row_gap: SPACE_XXS,
                gap: SPACE_XS,
                max_rows: 3,
                more_width: badge_width,
            },
            &items,
        );
        // Leader lines first so labels always paint on top of them.
        for callout in &layout.labels {
            let start = Pos2::new(callout.rect.center().x, callout.rect.bottom());
            painter.line_segment(
                [start, callout.anchor],
                Stroke::new(BORDER_DEFAULT, alpha(callout.color, 150)),
            );
            painter.circle_filled(callout.anchor, SPACE_XXS, alpha(callout.color, 220));
        }
        for callout in &layout.labels {
            painter.rect_filled(
                callout.rect,
                CornerRadius::same(RADIUS_SMALL as u8),
                alpha(bg(), 240),
            );
            painter.rect_stroke(
                callout.rect,
                CornerRadius::same(RADIUS_SMALL as u8),
                Stroke::new(BORDER_DEFAULT, alpha(callout.color, 220)),
                StrokeKind::Inside,
            );
            painter.text(
                callout.rect.center(),
                Align2::CENTER_CENTER,
                &callout.text,
                font.clone(),
                callout.color,
            );
        }
        if let Some(more) = &layout.more {
            painter.rect_filled(
                more.rect,
                CornerRadius::same(RADIUS_SMALL as u8),
                surface_3(),
            );
            painter.rect_stroke(
                more.rect,
                CornerRadius::same(RADIUS_SMALL as u8),
                Stroke::new(BORDER_DEFAULT, line_strong()),
                StrokeKind::Inside,
            );
            painter.text(
                more.rect.center(),
                Align2::CENTER_CENTER,
                &more.text,
                font,
                muted(),
            );
        }
    }

    fn draw_tack_pleat_handles(&self, painter: &egui::Painter, rect: Rect) {
        let handle_selected = |kind: DragKind, index: usize, line: usize| {
            self.drag_handle == Some(DragHandle { kind, index, line })
        };
        for (index, tack) in self.pattern.tacks.iter().enumerate() {
            let at = self.world_to_screen(rect, tack.at_a);
            let mut target_screen = None;
            match &tack.target {
                TackTarget::Point { at: target, .. } => {
                    let p = self.world_to_screen(rect, *target);
                    target_screen = Some(p);
                    painter.line_segment([at, p], Stroke::new(1.2_f32, alpha(info(), 180)));
                    painter.rect_filled(
                        Rect::from_center_size(p, Vec2::splat(7.0)),
                        CornerRadius::same(2),
                        warning(),
                    );
                    if handle_selected(DragKind::TackTarget, index, 0) {
                        painter.rect_stroke(
                            Rect::from_center_size(p, Vec2::splat(12.0)),
                            CornerRadius::same(3),
                            Stroke::new(1.8_f32, info()),
                            StrokeKind::Inside,
                        );
                    }
                }
                TackTarget::Line { start, end, .. } => {
                    let a = self.world_to_screen(rect, *start);
                    let b = self.world_to_screen(rect, *end);
                    painter.line_segment([a, b], Stroke::new(1.2_f32, alpha(info(), 180)));
                    for (kind, point) in [(DragKind::TackLineStart, a), (DragKind::TackLineEnd, b)]
                    {
                        painter.circle_filled(point, 3.6, warning());
                        if handle_selected(kind, index, 0) {
                            painter.circle_stroke(point, 6.5, Stroke::new(1.8_f32, info()));
                        }
                    }
                    let mid = Pos2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
                    painter.line_segment([at, mid], Stroke::new(1.0_f32, alpha(info(), 120)));
                }
                TackTarget::Edge { .. } => {
                    // The target is the whole edge or seam line on the target piece: draw its
                    // endpoints as fixed markers and the line between them.
                    if let Some((start, end)) =
                        muslin_core::tack_target_polyline(&self.pattern, &tack.target)
                    {
                        let a = self.world_to_screen(rect, start);
                        let b = self.world_to_screen(rect, end);
                        painter.line_segment([a, b], Stroke::new(1.4_f32, alpha(info(), 200)));
                        for point in [a, b] {
                            let marker = Rect::from_center_size(point, Vec2::splat(6.0));
                            painter.rect_stroke(
                                marker,
                                CornerRadius::same(2),
                                Stroke::new(1.8_f32, warning()),
                                StrokeKind::Inside,
                            );
                        }
                        let mid = Pos2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
                        painter.line_segment([at, mid], Stroke::new(1.0_f32, alpha(info(), 120)));
                    }
                }
            }
            let _ = target_screen;
            painter.rect_filled(
                Rect::from_center_size(at, Vec2::splat(7.0)),
                CornerRadius::same(2),
                brand(),
            );
            if handle_selected(DragKind::TackA, index, 0) {
                painter.rect_stroke(
                    Rect::from_center_size(at, Vec2::splat(12.0)),
                    CornerRadius::same(3),
                    Stroke::new(1.8_f32, info()),
                    StrokeKind::Inside,
                );
            }
        }
        for (index, pleat) in self.pattern.pleats.iter().enumerate() {
            let a = self.world_to_screen(rect, pleat.start);
            let b = self.world_to_screen(rect, pleat.end);
            stroke_polyline_dashed(
                painter,
                &[a, b],
                Stroke::new(1.6_f32, alpha(warning(), 190)),
                true,
            );
            for (kind, point) in [(DragKind::PleatStart, a), (DragKind::PleatEnd, b)] {
                painter.circle_filled(point, 4.0, warning());
                if handle_selected(kind, index, 0) {
                    painter.circle_stroke(point, 7.5, Stroke::new(1.8_f32, info()));
                }
            }
            let mid = Pos2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
            painter.text(
                mid + Vec2::new(8.0, 0.0),
                Align2::LEFT_CENTER,
                format!(
                    "{} · {:.0}×{:.0} mm",
                    pleat.id, pleat.width_mm, pleat.depth_mm
                ),
                FontId::new(11.0, FontFamily::Monospace),
                alpha(warning(), 220),
            );
        }
        for (piece_idx, piece) in self.pattern.pieces.iter().enumerate() {
            for (line_idx, line) in piece.internal_lines.iter().enumerate() {
                let Some(dart) = line.dart else { continue };
                let apex = self.world_to_screen(rect, dart.apex);
                let leg_a = self.world_to_screen(rect, dart.leg_a);
                let leg_b = self.world_to_screen(rect, dart.leg_b);
                for (kind, point, filled) in [
                    (DragKind::DartApex, apex, true),
                    (DragKind::DartLegA, leg_a, false),
                    (DragKind::DartLegB, leg_b, false),
                ] {
                    let rect_handle = Rect::from_center_size(point, Vec2::splat(7.0));
                    if filled {
                        painter.rect_filled(rect_handle, CornerRadius::same(2), brand());
                    } else {
                        painter.circle_filled(point, 3.6, warning());
                    }
                    if handle_selected(kind, piece_idx, line_idx) {
                        painter.rect_stroke(
                            Rect::from_center_size(point, Vec2::splat(12.0)),
                            CornerRadius::same(3),
                            Stroke::new(1.8_f32, info()),
                            StrokeKind::Inside,
                        );
                    }
                }
            }
        }
        if let Some(active) = self.drag_handle {
            if let Some(world) = self.handle_world_pos(active) {
                let p = self.world_to_screen(rect, world);
                painter.text(
                    p + Vec2::new(12.0, -12.0),
                    Align2::LEFT_CENTER,
                    "dragging",
                    FontId::new(11.0, FontFamily::Monospace),
                    info(),
                );
            }
        }
    }

    fn handle_world_pos(&self, handle: DragHandle) -> Option<PVec2> {
        match handle.kind {
            DragKind::TackA => self.pattern.tacks.get(handle.index).map(|tack| tack.at_a),
            DragKind::TackTarget => {
                self.pattern
                    .tacks
                    .get(handle.index)
                    .map(|tack| match &tack.target {
                        TackTarget::Point { at, .. } => *at,
                        TackTarget::Line { start, end, .. } => {
                            PVec2::new((start.x + end.x) * 0.5, (start.y + end.y) * 0.5)
                        }
                        TackTarget::Edge { .. } => {
                            muslin_core::tack_target_polyline(&self.pattern, &tack.target)
                                .map(|(a, b)| PVec2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5))
                                .unwrap_or(tack.at_a)
                        }
                    })
            }
            DragKind::TackLineStart => {
                self.pattern
                    .tacks
                    .get(handle.index)
                    .and_then(|tack| match &tack.target {
                        TackTarget::Line { start, .. } => Some(*start),
                        TackTarget::Point { .. } | TackTarget::Edge { .. } => None,
                    })
            }
            DragKind::TackLineEnd => {
                self.pattern
                    .tacks
                    .get(handle.index)
                    .and_then(|tack| match &tack.target {
                        TackTarget::Line { end, .. } => Some(*end),
                        TackTarget::Point { .. } | TackTarget::Edge { .. } => None,
                    })
            }
            DragKind::PleatStart => self.pattern.pleats.get(handle.index).map(|p| p.start),
            DragKind::PleatEnd => self.pattern.pleats.get(handle.index).map(|p| p.end),
            DragKind::DartApex | DragKind::DartLegA | DragKind::DartLegB => self
                .pattern
                .pieces
                .get(handle.index)
                .and_then(|piece| piece.internal_lines.get(handle.line))
                .and_then(|line| line.dart)
                .map(|dart| match handle.kind {
                    DragKind::DartApex => dart.apex,
                    DragKind::DartLegA => dart.leg_a,
                    DragKind::DartLegB => dart.leg_b,
                    _ => dart.apex,
                }),
        }
    }

    fn hit_handle(&self, pos: Pos2) -> Option<DragHandle> {
        let rect = self.last_rect();
        let mut best: Option<(f32, DragHandle)> = None;
        for index in 0..self.pattern.tacks.len() {
            let tack = &self.pattern.tacks[index];
            let mut candidates = vec![(DragKind::TackA, tack.at_a)];
            match &tack.target {
                TackTarget::Point { at, .. } => candidates.push((DragKind::TackTarget, *at)),
                TackTarget::Line { start, end, .. } => {
                    candidates.push((DragKind::TackLineStart, *start));
                    candidates.push((DragKind::TackLineEnd, *end));
                }
                TackTarget::Edge { .. } => {}
            }
            for (kind, world) in candidates {
                let d = self.world_to_screen(rect, world).distance(pos);
                if d <= 10.0 && best.as_ref().is_none_or(|b| d < b.0) {
                    best = Some((
                        d,
                        DragHandle {
                            kind,
                            index,
                            line: 0,
                        },
                    ));
                }
            }
        }
        for (piece_idx, piece) in self.pattern.pieces.iter().enumerate() {
            for (line_idx, line) in piece.internal_lines.iter().enumerate() {
                let Some(dart) = line.dart else { continue };
                for (kind, world) in [
                    (DragKind::DartApex, dart.apex),
                    (DragKind::DartLegA, dart.leg_a),
                    (DragKind::DartLegB, dart.leg_b),
                ] {
                    let d = self.world_to_screen(rect, world).distance(pos);
                    if d <= 10.0 && best.as_ref().is_none_or(|b| d < b.0) {
                        best = Some((
                            d,
                            DragHandle {
                                kind,
                                index: piece_idx,
                                line: line_idx,
                            },
                        ));
                    }
                }
            }
        }
        for index in 0..self.pattern.pleats.len() {
            let pleat = &self.pattern.pleats[index];
            for (kind, world) in [
                (DragKind::PleatStart, pleat.start),
                (DragKind::PleatEnd, pleat.end),
            ] {
                let d = self.world_to_screen(rect, world).distance(pos);
                if d <= 10.0 && best.as_ref().is_none_or(|b| d < b.0) {
                    best = Some((
                        d,
                        DragHandle {
                            kind,
                            index,
                            line: 0,
                        },
                    ));
                }
            }
        }
        best.map(|(_, handle)| handle)
    }

    fn update_handle_world(&mut self, handle: DragHandle, world: PVec2) -> Result<String, String> {
        if !world.x.is_finite() || !world.y.is_finite() {
            return Err("handle position must be finite".to_owned());
        }
        match handle.kind {
            DragKind::DartApex | DragKind::DartLegA | DragKind::DartLegB => {
                let piece_id = self
                    .pattern
                    .pieces
                    .get(handle.index)
                    .map(|piece| piece.id.clone())
                    .ok_or_else(|| "dart piece not found".to_owned())?;
                let line_id = self
                    .pattern
                    .pieces
                    .get(handle.index)
                    .and_then(|piece| piece.internal_lines.get(handle.line))
                    .map(|line| line.id.clone())
                    .ok_or_else(|| "dart not found".to_owned())?;
                let (apex, leg_a, leg_b) = match handle.kind {
                    DragKind::DartApex => (Some(world), None, None),
                    DragKind::DartLegA => (None, Some(world), None),
                    DragKind::DartLegB => (None, None, Some(world)),
                    _ => (None, None, None),
                };
                update_dart(&mut self.pattern, &piece_id, &line_id, apex, leg_a, leg_b)
                    .map_err(|err| err.to_string())?;
                Ok(format!(
                    "Moved dart '{}' handle to ({:.0}, {:.0}) mm",
                    line_id, world.x, world.y
                ))
            }
            DragKind::PleatStart | DragKind::PleatEnd => {
                let mut pleat = self
                    .pattern
                    .pleats
                    .get(handle.index)
                    .cloned()
                    .ok_or_else(|| "pleat not found".to_owned())?;
                if handle.kind == DragKind::PleatStart {
                    pleat.start = world;
                } else {
                    pleat.end = world;
                }
                set_pleat(&mut self.pattern, pleat.clone()).map_err(|err| err.to_string())?;
                Ok(format!(
                    "Moved pleat '{}' handle to ({:.0}, {:.0}) mm",
                    pleat.id, world.x, world.y
                ))
            }
            _ => {
                let mut tack = self
                    .pattern
                    .tacks
                    .get(handle.index)
                    .cloned()
                    .ok_or_else(|| "tack not found".to_owned())?;
                match handle.kind {
                    DragKind::TackA => tack.at_a = world,
                    DragKind::TackTarget => match &mut tack.target {
                        TackTarget::Point { at, .. } => *at = world,
                        TackTarget::Line { start, end, .. } => {
                            let delta = PVec2::new(world.x - start.x, world.y - start.y);
                            *start = world;
                            end.x += delta.x;
                            end.y += delta.y;
                        }
                        TackTarget::Edge { .. } => return Err(
                            "tack target is a whole edge or seam line; edit the tack to change it"
                                .to_owned(),
                        ),
                    },
                    DragKind::TackLineStart => match &mut tack.target {
                        TackTarget::Line { start, .. } => *start = world,
                        TackTarget::Point { .. } | TackTarget::Edge { .. } => {
                            return Err("tack target is not a line".to_owned())
                        }
                    },
                    DragKind::TackLineEnd => match &mut tack.target {
                        TackTarget::Line { end, .. } => *end = world,
                        TackTarget::Point { .. } | TackTarget::Edge { .. } => {
                            return Err("tack target is not a line".to_owned())
                        }
                    },
                    DragKind::PleatStart
                    | DragKind::PleatEnd
                    | DragKind::DartApex
                    | DragKind::DartLegA
                    | DragKind::DartLegB => unreachable!(),
                }
                set_tack(&mut self.pattern, tack.clone()).map_err(|err| err.to_string())?;
                Ok(format!(
                    "Moved tack '{}' handle to ({:.0}, {:.0}) mm",
                    tack.id, world.x, world.y
                ))
            }
        }
    }

    fn demo_handle_drag(&mut self, kind: DragKind) {
        let handle = match kind {
            DragKind::TackA
            | DragKind::TackTarget
            | DragKind::TackLineStart
            | DragKind::TackLineEnd => {
                let preferred = self.pattern.tacks.iter().enumerate().find(|(_, tack)| {
                    matches!(
                        (&kind, &tack.target),
                        (DragKind::TackLineStart, TackTarget::Line { .. })
                            | (DragKind::TackLineEnd, TackTarget::Line { .. })
                            | (DragKind::TackTarget, TackTarget::Point { .. })
                            | (DragKind::TackA, _)
                    )
                });
                preferred.map(|(index, _)| DragHandle {
                    kind,
                    index,
                    line: 0,
                })
            }
            DragKind::PleatStart | DragKind::PleatEnd => {
                self.pattern.pleats.first().map(|_| DragHandle {
                    kind,
                    index: 0,
                    line: 0,
                })
            }
            DragKind::DartApex | DragKind::DartLegA | DragKind::DartLegB => self
                .pattern
                .pieces
                .iter()
                .enumerate()
                .find_map(|(piece_idx, piece)| {
                    piece
                        .internal_lines
                        .iter()
                        .enumerate()
                        .find(|(_, line)| line.dart.is_some())
                        .map(|(line_idx, _)| DragHandle {
                            kind,
                            index: piece_idx,
                            line: line_idx,
                        })
                }),
        };
        let Some(handle) = handle else {
            return;
        };
        let Some(origin) = self.handle_world_pos(handle) else {
            return;
        };
        let offset = match kind {
            DragKind::TackA => (34.0, 18.0),
            DragKind::TackTarget => (0.0, 24.0),
            DragKind::TackLineStart => (-26.0, 14.0),
            DragKind::TackLineEnd => (26.0, 14.0),
            DragKind::PleatStart => (28.0, 20.0),
            DragKind::PleatEnd => (-26.0, 24.0),
            DragKind::DartApex => (-20.0, -15.0),
            DragKind::DartLegA => (14.0, 12.0),
            DragKind::DartLegB => (-14.0, 12.0),
        };
        self.drag_before = Some(self.pattern.clone());
        self.drag_handle = Some(handle);
        let target = PVec2::new(origin.x + offset.0, origin.y + offset.1);
        match self.update_handle_world(handle, target) {
            Ok(message) => {
                self.status_message = format!("Dragging: {message}");
                self.sim_stale = self.result.is_some();
            }
            Err(err) => {
                self.drag_handle = None;
                self.drag_before = None;
                self.status_message = format!("Could not drag handle: {err}");
            }
        }
    }

    fn draw_canvas_chrome(&self, painter: &egui::Painter, rect: Rect) {
        let chip_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 12.0, rect.top() + 24.0),
            Vec2::new(142.0, 26.0),
        );
        painter.rect_filled(chip_rect, CornerRadius::same(6), alpha(bg(), 200));
        painter.rect_stroke(
            chip_rect,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, alpha(line_strong(), 200)),
            StrokeKind::Inside,
        );
        draw_icon(
            painter,
            Rect::from_center_size(
                Pos2::new(chip_rect.left() + 16.0, chip_rect.center().y),
                Vec2::splat(14.0),
            ),
            "spline",
            muted(),
            1.5,
        );
        painter.text(
            Pos2::new(chip_rect.left() + 28.0, chip_rect.center().y),
            Align2::LEFT_CENTER,
            format!("Pattern  {}%", (self.view.zoom * 100.0).round() as i32),
            FontId::new(12.0, FontFamily::Proportional),
            muted(),
        );
        if let Some(world) = self.pointer_world {
            painter.text(
                Pos2::new(rect.right() - 14.0, rect.top() + 14.0),
                Align2::RIGHT_TOP,
                format!("x {:.0}  y {:.0} mm", world.x, world.y),
                FontId::new(11.0, FontFamily::Monospace),
                alpha(faint(), 220),
            );
        }
        if self.show_measurements {
            let mut lines = vec![
                format!(
                    "PATTERN {} PCS  {} SEAMS  {} PINS  {} TACKS  {} PLEATS",
                    self.pattern.pieces.len(),
                    self.pattern.sewing.len(),
                    self.pattern.pins.len(),
                    self.pattern.tacks.len(),
                    self.pattern.pleats.len()
                ),
                format!("FABRIC {}", self.settings.fabric.label().to_uppercase()),
            ];
            if let Some(index) = self.selected_piece {
                if let Some(piece) = self.pattern.pieces.get(index) {
                    let poly = sample_path(&piece.outline, 16);
                    let mut area = 0.0_f64;
                    let mut perimeter = 0.0_f64;
                    for i in 0..poly.len() {
                        let a = poly[i];
                        let b = poly[(i + 1) % poly.len()];
                        area += a.x * b.y - b.x * a.y;
                        perimeter += (b - a).length();
                    }
                    lines.push(format!(
                        "SELECTED {}  {:.3} M2  {:.0} MM",
                        piece.id.to_uppercase(),
                        area.abs() * 0.5 / 1_000_000.0,
                        perimeter
                    ));
                }
            }
            let width = 320.0_f32;
            let panel = Rect::from_min_size(
                Pos2::new(rect.right() - 14.0 - width, rect.top() + 38.0),
                Vec2::new(width, lines.len() as f32 * 15.0 + 14.0),
            );
            painter.rect_filled(panel, CornerRadius::same(6), alpha(bg(), 210));
            painter.rect_stroke(
                panel,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, alpha(line_strong(), 200)),
                StrokeKind::Inside,
            );
            for (line_index, line) in lines.iter().enumerate() {
                painter.text(
                    Pos2::new(
                        panel.right() - 10.0,
                        panel.top() + 7.0 + line_index as f32 * 15.0,
                    ),
                    Align2::RIGHT_TOP,
                    line,
                    FontId::new(11.0, FontFamily::Monospace),
                    if line_index == 0 { muted() } else { text() },
                );
            }
        }
    }

    fn handle_canvas_input(&mut self, ui: &mut Ui, rect: Rect, response: &egui::Response) {
        let hover_pos = response.hover_pos();
        if let Some(pos) = hover_pos {
            self.pointer_world = Some(self.screen_to_world(rect, pos));
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if response.hovered() && scroll.abs() > 0.1 {
                let before = self.screen_to_world(rect, pos);
                let factor = (scroll * 0.0015).exp();
                self.view.zoom = (self.view.zoom * factor).clamp(0.03, 8.0);
                let after = self.screen_to_world(rect, pos);
                self.view.center = PVec2::new(
                    self.view.center.x + (before.x - after.x),
                    self.view.center.y + (before.y - after.y),
                );
            }
        } else {
            self.pointer_world = None;
        }

        let middle_down = ui.input(|i| i.pointer.button_down(PointerButton::Middle));
        if response.dragged() && (self.tool == Tool::Pan || middle_down) {
            let delta = response.drag_delta();
            self.view.center.x -= delta.x as f64 / self.view.zoom as f64;
            self.view.center.y += delta.y as f64 / self.view.zoom as f64;
            return;
        }

        if response.drag_started() {
            if let Some(pos) = response.interact_pointer_pos() {
                let world = self.screen_to_world(rect, pos);
                match self.tool {
                    Tool::Select => {
                        if self.begin_selection_drag(pos) {
                            // Selection centre or rotation knob drag started.
                        } else if let Some(handle) = self.hit_handle(pos) {
                            self.selected_sewing = None;
                            self.drag_handle = Some(handle);
                            self.drag_before = Some(self.pattern.clone());
                            self.status_message = "Dragging tack or pleat handle".to_owned();
                        } else if let Some(hit) = self.hit_vertex(rect, pos) {
                            self.selected_piece = Some(hit.piece);
                            self.selected_vertex = Some(VertexSel {
                                piece: hit.piece,
                                segment: hit.segment.clone(),
                                field: hit.field,
                            });
                            self.selected_sewing = None;
                            self.drag_point = Some(VertexSel {
                                piece: hit.piece,
                                segment: hit.segment.clone(),
                                field: hit.field,
                            });
                            self.drag_before = Some(self.pattern.clone());
                        } else if let Some(piece_idx) = self.hit_piece(world) {
                            self.selected_piece = Some(piece_idx);
                            self.selected_vertex = None;
                            self.selected_sewing = None;
                        } else {
                            // Empty canvas: start a rubber-band selection box.
                            self.band_select = Some((pos, pos));
                            self.band_additive = ui.input(|i| i.modifiers.shift);
                        }
                    }
                    Tool::InternalLine | Tool::Dart | Tool::Grainline => {
                        let snapped = self.snap_world(world);
                        self.line_drag_start = Some(snapped);
                        self.line_drag_preview = Some(snapped);
                    }
                    _ => {}
                }
            }
        }

        if response.dragged() {
            if let Some(pos) = response.interact_pointer_pos() {
                let world = self.screen_to_world(rect, pos);
                if let Some((_, end)) = self.band_select.as_mut() {
                    *end = pos;
                } else if self.sel_drag.is_some() {
                    self.update_selection_drag(pos);
                } else if let Some(vertex) = self.drag_point.clone() {
                    if let Some(piece) = self.pattern.pieces.get(vertex.piece) {
                        let piece_id = piece.id.clone();
                        let world = self.snap_world(world);
                        let result = set_outline_point(
                            &mut self.pattern,
                            &piece_id,
                            vertex.segment.as_deref(),
                            vertex.field,
                            world,
                        );
                        match result {
                            Ok(()) => {
                                self.sim_stale = self.result.is_some();
                                self.status_message = format!(
                                    "Moved point on '{}' to ({:.0}, {:.0}) mm",
                                    piece_id, world.x, world.y
                                );
                            }
                            Err(err) => {
                                if let Some(before) = &self.drag_before {
                                    self.pattern = before.clone();
                                }
                                self.status_message = format!("Edit rejected: {err}");
                            }
                        }
                    }
                } else if let Some(handle) = self.drag_handle {
                    let world = self.snap_world(world);
                    match self.update_handle_world(handle, world) {
                        Ok(message) => {
                            self.sim_stale = self.result.is_some();
                            self.status_message = format!("Dragging: {message}");
                        }
                        Err(err) => {
                            if let Some(before) = &self.drag_before {
                                self.pattern = before.clone();
                            }
                            self.status_message = format!("Edit rejected: {err}");
                        }
                    }
                } else if self.line_drag_start.is_some() {
                    self.line_drag_preview = Some(self.snap_world(world));
                }
            }
        }

        if response.drag_stopped() {
            if let Some((start, end)) = self.band_select.take() {
                self.finish_band_select(start, end);
            }
            if self.sel_drag.is_some() {
                self.finish_selection_drag();
            }
            let dragged_kind = self.drag_handle.map(|handle| handle.kind);
            if self.drag_handle.take().is_some() {
                if let Some(before) = self.drag_before.take() {
                    if self.pattern != before {
                        let message = self
                            .status_message
                            .strip_prefix("Dragging: ")
                            .unwrap_or(&self.status_message)
                            .to_owned();
                        if matches!(
                            dragged_kind,
                            Some(
                                DragKind::DartApex
                                    | DragKind::DartLegA
                                    | DragKind::DartLegB
                                    | DragKind::PleatStart
                                    | DragKind::PleatEnd
                            )
                        ) {
                            self.on_pattern_edited_live(&message);
                        } else {
                            self.on_pattern_edited(&message);
                        }
                    }
                }
                self.drag_point = None;
            }
            if let Some(before) = self.drag_before.take() {
                if self.pattern != before {
                    self.drag_point = None;
                    self.on_pattern_edited(&self.status_message.clone());
                } else {
                    self.drag_point = None;
                }
            }
            if let (Some(start), Some(end)) =
                (self.line_drag_start.take(), self.line_drag_preview.take())
            {
                if start.distance(end) > 8.0 {
                    self.finish_internal_line(start, end);
                }
            }
        }

        if response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                let world = self.screen_to_world(rect, pos);
                let shift = ui.input(|i| i.modifiers.shift);
                self.handle_canvas_click(pos, world, shift);
            }
        }
    }

    fn handle_canvas_click(&mut self, pos: Pos2, world: PVec2, shift: bool) {
        match self.tool {
            Tool::Select => {
                if shift {
                    self.toggle_selection_at(pos);
                    if let Some(item) = self.hit_selection_item(pos) {
                        self.status_message = format!(
                            "Selection: {} item(s){}",
                            self.selection.len(),
                            if self.selection.contains(&item) {
                                " (+)"
                            } else {
                                " (-)"
                            }
                        );
                    }
                    return;
                }
                if self.hit_handle(pos).is_some() {
                    return;
                }
                if let Some(hit) = self.hit_vertex_piece(pos) {
                    // hit_vertex_piece returns (piece_idx, VertexSel)
                    self.selected_piece = Some(hit.0);
                    self.selected_vertex = Some(hit.1);
                    self.selected_sewing = None;
                } else if let Some(piece_idx) = self.hit_piece(world) {
                    self.selected_piece = Some(piece_idx);
                    self.selected_vertex = None;
                    self.selected_sewing = None;
                } else {
                    self.selected_piece = None;
                    self.selected_vertex = None;
                    self.selected_sewing = None;
                }
            }
            Tool::AddPoint => {
                if let Some(hit) = self.hit_segment(pos) {
                    let piece_id = self.pattern.pieces[hit.piece].id.clone();
                    let old = self.pattern.clone();
                    match add_point(&mut self.pattern, &piece_id, &hit.segment, hit.t) {
                        Ok(new_id) => {
                            self.selected_piece = Some(hit.piece);
                            self.selected_vertex = Some(VertexSel {
                                piece: hit.piece,
                                segment: Some(new_id.clone()),
                                field: PointField::To,
                            });
                            self.on_pattern_edited(&format!(
                                "Added point on '{}' segment '{}'",
                                piece_id, hit.segment
                            ));
                        }
                        Err(err) => {
                            self.pattern = old;
                            self.status_message = format!("Could not add point: {err}");
                        }
                    }
                }
            }
            Tool::RemovePoint => {
                if let Some(hit) = self.hit_vertex_piece(pos) {
                    let (piece_idx, vertex) = hit;
                    if vertex.field != PointField::To {
                        self.status_message = "Pick a segment end point to remove.".to_owned();
                        return;
                    }
                    let Some(segment_id) = vertex.segment else {
                        return;
                    };
                    let piece_id = self.pattern.pieces[piece_idx].id.clone();
                    let old = self.pattern.clone();
                    match remove_point(&mut self.pattern, &piece_id, &segment_id) {
                        Ok(()) => {
                            self.selected_vertex = None;
                            self.selected_piece = Some(piece_idx);
                            self.on_pattern_edited(&format!(
                                "Removed point from '{}' segment '{}'",
                                piece_id, segment_id
                            ));
                        }
                        Err(err) => {
                            self.pattern = old;
                            self.status_message = format!("Could not remove point: {err}");
                        }
                    }
                }
            }
            Tool::Seam => {
                if let Some(hit) = self.hit_segment(pos) {
                    let piece = &self.pattern.pieces[hit.piece];
                    let piece_id = piece.id.clone();
                    let existing = piece
                        .seam_lines
                        .iter()
                        .find(|seam| {
                            seam.segment_ids.len() == 1 && seam.segment_ids[0] == hit.segment
                        })
                        .map(|seam| seam.id.clone());
                    let old = self.pattern.clone();
                    if let Some(seam_id) = existing {
                        match remove_seam(&mut self.pattern, &piece_id, &seam_id) {
                            Ok(()) => {
                                self.selected_sewing = None;
                                self.on_pattern_edited(&format!("Removed seam '{seam_id}'"));
                            }
                            Err(err) => {
                                self.pattern = old;
                                self.status_message = format!("Could not remove seam: {err}");
                            }
                        }
                    } else {
                        let mut seam_id = format!("{}_seam", hit.segment);
                        let mut n = 1;
                        while self.pattern.pieces[hit.piece]
                            .seam_lines
                            .iter()
                            .any(|seam| seam.id == seam_id)
                        {
                            seam_id = format!("{}_seam_{n}", hit.segment);
                            n += 1;
                        }
                        let name = format!("{} seam", hit.segment.replace('_', " "));
                        match add_seam(
                            &mut self.pattern,
                            &piece_id,
                            &seam_id,
                            &name,
                            vec![hit.segment.clone()],
                        ) {
                            Ok(()) => {
                                self.selected_piece = Some(hit.piece);
                                self.on_pattern_edited(&format!("Added seam '{seam_id}'"));
                            }
                            Err(err) => {
                                self.pattern = old;
                                self.status_message = format!("Could not add seam: {err}");
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn finish_internal_line(&mut self, start: PVec2, end: PVec2) {
        let start = self.snap_world(start);
        let end = self.snap_world(end);
        let Some(piece_idx) = self.selected_piece.or_else(|| self.hit_piece(start)) else {
            self.status_message = "Select a piece before drawing an internal line.".to_owned();
            return;
        };
        let piece_id = self.pattern.pieces[piece_idx].id.clone();
        let (prefix, name, kind) = match self.tool {
            Tool::Dart => ("dart", "Dart", InternalLineKind::Dart),
            Tool::Grainline => ("grain", "Grain line", InternalLineKind::Grainline),
            _ => ("guide", "Guide line", InternalLineKind::Guide),
        };
        let mut index = self.pattern.pieces[piece_idx].internal_lines.len() + 1;
        let id = loop {
            let candidate = format!("{prefix}-{index}");
            if !self.pattern.pieces[piece_idx]
                .internal_lines
                .iter()
                .any(|line| line.id == candidate)
            {
                break candidate;
            }
            index += 1;
        };
        let old = self.pattern.clone();
        let result = if self.tool == Tool::Dart {
            let axis = end - start;
            let length = axis.length();
            if length < 1.0 {
                Err(muslin_core::MuslinError::InvalidPattern(
                    "Dart length must be at least 1 mm.".to_owned(),
                ))
            } else {
                let normal = PVec2::new(-axis.y / length, axis.x / length);
                let half = 15.0_f64.min(length * 0.35);
                add_dart(
                    &mut self.pattern,
                    &piece_id,
                    &id,
                    name,
                    start,
                    end + normal * half,
                    end - normal * half,
                )
            }
        } else {
            add_internal_line(&mut self.pattern, &piece_id, &id, name, kind, start, end)
        };
        match result {
            Ok(()) => {
                if self.tool == Tool::Dart {
                    self.on_pattern_edited_live(&format!("Added {name} '{id}' on '{piece_id}'"));
                } else {
                    self.on_pattern_edited(&format!("Added {name} '{id}' on '{piece_id}'"));
                }
            }
            Err(err) => {
                self.pattern = old;
                self.status_message = format!("Could not add internal line: {err}");
            }
        }
    }

    fn hit_vertex_piece(&self, pos: Pos2) -> Option<(usize, VertexSel)> {
        let tolerance = 9.0_f32;
        let mut best: Option<(f32, usize, VertexSel)> = None;
        for (piece_idx, piece) in self.pattern.pieces.iter().enumerate() {
            let start_screen = self.world_to_screen(self.last_rect(), piece.outline.start);
            let d = start_screen.distance(pos);
            if d <= tolerance && best.as_ref().is_none_or(|b| d < b.0) {
                best = Some((
                    d,
                    piece_idx,
                    VertexSel {
                        piece: piece_idx,
                        segment: None,
                        field: PointField::Start,
                    },
                ));
            }
            for segment in &piece.outline.segments {
                let screen = self.world_to_screen(self.last_rect(), segment.geometry.to());
                let d = screen.distance(pos);
                if d <= tolerance && best.as_ref().is_none_or(|b| d < b.0) {
                    best = Some((
                        d,
                        piece_idx,
                        VertexSel {
                            piece: piece_idx,
                            segment: Some(segment.id.clone()),
                            field: PointField::To,
                        },
                    ));
                }
                if let SegmentGeometry::Cubic { c1, c2, .. } = &segment.geometry {
                    for (field, point) in [(PointField::C1, *c1), (PointField::C2, *c2)] {
                        let screen = self.world_to_screen(self.last_rect(), point);
                        let d = screen.distance(pos);
                        if d <= tolerance && best.as_ref().is_none_or(|b| d < b.0) {
                            best = Some((
                                d,
                                piece_idx,
                                VertexSel {
                                    piece: piece_idx,
                                    segment: Some(segment.id.clone()),
                                    field,
                                },
                            ));
                        }
                    }
                }
            }
        }
        best.map(|(_, piece, vertex)| (piece, vertex))
    }

    fn last_rect(&self) -> Rect {
        self.canvas_rect
    }

    fn hit_vertex(&self, _rect: Rect, pos: Pos2) -> Option<VertexHit> {
        let (piece_idx, vertex) = self.hit_vertex_piece(pos)?;
        Some(VertexHit {
            piece: piece_idx,
            segment: vertex.segment,
            field: vertex.field,
        })
    }

    fn hit_segment(&self, pos: Pos2) -> Option<SegmentHit> {
        let rect = self.last_rect();
        let tolerance = 8.0_f32;
        let mut best: Option<(f32, SegmentHit)> = None;
        for (piece_idx, piece) in self.pattern.pieces.iter().enumerate() {
            for segment in &piece.outline.segments {
                let start = piece
                    .outline
                    .segment_start(piece.outline.segment_index(&segment.id).unwrap_or(0))
                    .unwrap_or(piece.outline.start);
                let samples = sample_segment(segment, start, 32);
                for pair in samples.windows(2) {
                    let a = self.world_to_screen(rect, pair[0]);
                    let b = self.world_to_screen(rect, pair[1]);
                    let ab = b - a;
                    let len_sq = ab.length_sq();
                    if len_sq <= 1e-6 {
                        continue;
                    }
                    let t = ((pos - a).dot(ab) / len_sq).clamp(0.0, 1.0);
                    let closest = a + ab * t;
                    let d = closest.distance(pos);
                    if d <= tolerance && best.as_ref().is_none_or(|b| d < b.0) {
                        let index = samples.iter().position(|p| *p == pair[0]).unwrap_or(0);
                        let local_t = (index as f64 + t as f64) / (samples.len() - 1) as f64;
                        best = Some((
                            d,
                            SegmentHit {
                                piece: piece_idx,
                                segment: segment.id.clone(),
                                t: local_t.clamp(0.02, 0.98),
                            },
                        ));
                    }
                }
            }
        }
        best.map(|(_, hit)| hit)
    }

    fn hit_piece(&self, world: PVec2) -> Option<usize> {
        for (index, piece) in self.pattern.pieces.iter().enumerate().rev() {
            let poly = sample_path(&piece.outline, 18);
            if point_in_polygon(world, &poly) {
                return Some(index);
            }
        }
        None
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.modal.is_some() || ctx.egui_wants_keyboard_input() || self.headless {
            return;
        }
        let (undo, redo, play, key) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            let shift = i.modifiers.shift;
            (
                cmd && !shift && i.key_pressed(egui::Key::Z),
                (cmd && shift && i.key_pressed(egui::Key::Z))
                    || (cmd && i.key_pressed(egui::Key::Y)),
                i.key_pressed(egui::Key::Space),
                if i.key_pressed(egui::Key::V) {
                    Some(Tool::Select)
                } else if i.key_pressed(egui::Key::H) {
                    Some(Tool::Pan)
                } else if i.key_pressed(egui::Key::P) {
                    Some(Tool::AddPoint)
                } else if i.key_pressed(egui::Key::X) {
                    Some(Tool::RemovePoint)
                } else if i.key_pressed(egui::Key::S) {
                    Some(Tool::Seam)
                } else if i.key_pressed(egui::Key::I) {
                    Some(Tool::InternalLine)
                } else if i.key_pressed(egui::Key::D) {
                    Some(Tool::Dart)
                } else if i.key_pressed(egui::Key::G) {
                    Some(Tool::Grainline)
                } else {
                    None
                },
            )
        });
        if undo {
            self.undo();
        }
        if redo {
            self.redo();
        }
        if play && self.frames.len() > 1 {
            self.playing = !self.playing;
            self.play_accum = 0.0;
        }
        if let Some(tool) = key {
            self.tool = tool;
        }
        let (delete, snap_toggle) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Delete),
                i.key_pressed(egui::Key::N),
            )
        });
        if delete {
            if self.mode == ViewMode::View2d && !self.selection.is_empty() {
                self.delete_selected();
            } else {
                self.delete_selected_piece();
            }
        }
        if snap_toggle {
            self.snap_enabled = !self.snap_enabled;
            self.status_message = if self.snap_enabled {
                "Snap on: points and lines snap to 5 mm.".to_owned()
            } else {
                "Snap off: free placement.".to_owned()
            };
        }
    }

    /// Draw and update the whole editor for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        crate::spectrum::apply(&ctx, self.theme_mode);
        self.poll_simulation(&ctx);
        self.poll_ai(&ctx);
        self.tick_playback(&ctx);
        self.handle_shortcuts(&ctx);
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested && self.dirty && self.pending_action != Some(PendingAction::Quit) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending_action = Some(PendingAction::Quit);
            self.modal = Some(ModalKind::ConfirmDiscard);
        }
        if matches!(
            self.headless_ui.as_deref(),
            Some("spectrum-workbench")
                | Some("spectrum-workbench-bottom")
                | Some("spectrum-gallery")
        ) {
            let offset = if self.headless_ui.as_deref() == Some("spectrum-workbench-bottom") {
                1080.0
            } else {
                0.0
            };
            crate::workbench::draw(ui, offset);
            return;
        }
        let central_width = ctx.content_rect().width() - rail_width() - inspector_width();
        self.draw_modal(&ctx);
        self.draw_top_bar(ui, central_width);
        self.draw_status_bar(ui);
        self.draw_rail(ui);
        self.draw_inspector(ui);
        self.draw_central(ui);
        if self.sim_running() || self.playing {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }
}

impl eframe::App for MuslinApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.ui(ui);
    }
}

const AI_PREVIEW_SIZE: [u32; 2] = [1120, 600];
const AI_STEP_IDS: [&str; 8] = [
    "input", "pattern", "sew", "simulate", "retopo", "uv", "texture", "export",
];

struct AiInspectorInfo {
    pattern_name: String,
    summary: String,
    fields: Vec<(String, String)>,
    steps: Vec<muslin_core::WorkflowStep>,
}

/// Shortest mesh-edge path across piece `piece_index` from its top boundary to its bottom
/// boundary near the piece's centre line. Cutting every edge on this path splits the UV island.
fn demo_uv_cut_path(result: &muslin_core::SimulationResult, piece_index: usize) -> Vec<(u32, u32)> {
    let Some(piece) = result.pieces.get(piece_index) else {
        return Vec::new();
    };
    let [start_tri, end_tri] = piece.triangle_range;
    let mut edge_count: std::collections::BTreeMap<(u32, u32), usize> =
        std::collections::BTreeMap::new();
    let mut vertices: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
    for tri in result.triangles.iter().take(end_tri).skip(start_tri) {
        for k in 0..3 {
            let a = tri[k];
            let b = tri[(k + 1) % 3];
            let key = (a.min(b), a.max(b));
            *edge_count.entry(key).or_insert(0) += 1;
            vertices.insert(a);
        }
    }
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &v in &vertices {
        let p = result.positions_m[v as usize];
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    if !min_x.is_finite() || !min_y.is_finite() {
        return Vec::new();
    }
    let cx = (min_x + max_x) * 0.5;
    let mut boundary: Vec<u32> = Vec::new();
    for (&(a, b), &count) in &edge_count {
        if count == 1 {
            boundary.push(a);
            boundary.push(b);
        }
    }
    boundary.sort_unstable();
    boundary.dedup();
    let pick = |target_y: f64| -> Option<u32> {
        boundary.iter().copied().min_by(|&a, &b| {
            let pa = result.positions_m[a as usize];
            let pb = result.positions_m[b as usize];
            let da = (pa.x - cx).powi(2) + (pa.y - target_y).powi(2);
            let db = (pb.x - cx).powi(2) + (pb.y - target_y).powi(2);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
    };
    let (Some(source), Some(sink)) = (pick(max_y), pick(min_y)) else {
        return Vec::new();
    };
    if source == sink {
        return Vec::new();
    }
    let mut adjacency: std::collections::BTreeMap<u32, Vec<u32>> =
        std::collections::BTreeMap::new();
    for &(a, b) in edge_count.keys() {
        adjacency.entry(a).or_default().push(b);
        adjacency.entry(b).or_default().push(a);
    }
    let mut queue = std::collections::VecDeque::new();
    let mut parent: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
    queue.push_back(source);
    parent.insert(source, source);
    while let Some(v) = queue.pop_front() {
        if v == sink {
            break;
        }
        if let Some(neighbors) = adjacency.get(&v) {
            for &n in neighbors {
                if let std::collections::btree_map::Entry::Vacant(entry) = parent.entry(n) {
                    entry.insert(v);
                    queue.push_back(n);
                }
            }
        }
    }
    if !parent.contains_key(&sink) {
        return Vec::new();
    }
    let mut path = Vec::new();
    let mut current = sink;
    while current != source {
        let prev = parent[&current];
        path.push((prev, current));
        current = prev;
    }
    path
}

fn ai_step_for_demo(demo: &str) -> &'static str {
    match demo {
        "generate-input" => "input",
        "generate-pattern" => "pattern",
        "generate-sew" => "sew",
        "generate-sim" | "generate-simulate" => "simulate",
        "generate-retopo" | "generate-retopo-overlay" => "retopo",
        "generate-uv" | "generate-uv-edit" => "uv",
        "generate-export" => "export",
        _ => "texture",
    }
}

fn ai_step_icon(id: &str) -> &'static str {
    match id {
        "input" => "file-plus",
        "pattern" => "pen-line",
        "sew" => "scissors",
        "simulate" => "play",
        "retopo" => "graph",
        "uv" => "box",
        "texture" => "media",
        "export" => "download",
        _ => "sparkles",
    }
}

fn ai_primary_button(label: &str, enabled: bool) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(format!(" {label} "))
            .size(TEXT_BODY_MEDIUM)
            .strong()
            .color(if enabled { on_brand() } else { muted() }),
    )
    .fill(if enabled { brand() } else { surface_3() })
    .stroke(Stroke::new(1.0_f32, if enabled { brand() } else { line() }))
    .corner_radius(CornerRadius::same(6))
    .min_size(Vec2::new(190.0, 36.0))
}

fn fit_rect_in(rect: Rect, aspect: f32) -> Rect {
    let aspect = aspect.max(0.01);
    let size = rect.size();
    let fitted = if size.x / size.y.max(1.0) > aspect {
        Vec2::new(size.y * aspect, size.y)
    } else {
        Vec2::new(size.x, size.x / aspect)
    };
    Rect::from_center_size(rect.center(), fitted)
}

fn paint_wrapped(
    painter: &egui::Painter,
    pos: Pos2,
    width: f32,
    text: &str,
    size: f32,
    color: Color32,
) -> f32 {
    let galley = painter.layout(
        text.to_owned(),
        FontId::new(size, FontFamily::Proportional),
        color,
        width.max(40.0),
    );
    let height = galley.size().y;
    painter.galley(pos, galley, color);
    height
}

fn export_generated_files(
    data: &GeneratedDesign,
    dir: &Path,
    paint: &FabricPaint,
    uv_method: UvMethod,
) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|err| format!("creating {}: {err}", dir.display()))?;
    data.flow
        .pattern
        .save(&dir.join("pattern.muslin"))
        .map_err(|err| err.to_string())?;
    write_textured_retopo_obj(&data.retopo, &data.texture, &dir.join("retopo.obj"))
        .map_err(|err| err.to_string())?;
    let obj_options = ObjOptions {
        uv_method,
        ..ObjOptions::default()
    };
    write_obj_with_texture(
        &data.flow.result,
        &dir.join("garment.obj"),
        &obj_options,
        paint,
    )
    .map_err(|err| err.to_string())?;
    let gltf_options = GltfOptions::default();
    write_gltf_with_texture(
        &data.flow.result,
        &dir.join("garment.gltf"),
        &gltf_options,
        paint,
    )
    .map_err(|err| err.to_string())?;
    write_glb_with_texture(
        &data.flow.result,
        &dir.join("garment.glb"),
        &gltf_options,
        paint,
    )
    .map_err(|err| err.to_string())?;
    let fbx = export_fbx_with_texture(&data.flow.result, &obj_options, paint)
        .map_err(|err| err.to_string())?;
    std::fs::write(dir.join("garment.fbx"), fbx).map_err(|err| err.to_string())?;
    write_texture_png(&data.texture, &dir.join("muslin_fabric_texture.png"))
        .map_err(|err| err.to_string())?;
    let expected = [
        "pattern.muslin",
        "retopo.obj",
        "retopo.mtl",
        "retopo_texture.png",
        "garment.obj",
        "garment.mtl",
        "garment_texture.png",
        "garment.fbx",
        "garment.gltf",
        "garment.glb",
        "muslin_fabric_texture.png",
    ];
    let written = expected
        .iter()
        .filter(|name| dir.join(name).is_file())
        .count();
    Ok(format!(
        "Exported {written} files to {}: pattern.muslin, retopo.obj/.mtl/_texture.png, garment.obj/.mtl/_texture.png, garment.fbx, garment.gltf, garment.glb, muslin_fabric_texture.png",
        dir.display()
    ))
}

fn draw_ai_pattern(
    painter: &egui::Painter,
    rect: Rect,
    pattern: &Pattern,
    show_sewing: bool,
    compact: bool,
) {
    let p = painter.with_clip_rect(rect);
    p.rect_filled(rect, CornerRadius::same(6), surface_2());
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for piece in &pattern.pieces {
        for point in sample_path(&piece.outline, 10) {
            min_x = min_x.min(point.x);
            max_x = max_x.max(point.x);
            min_y = min_y.min(point.y);
            max_y = max_y.max(point.y);
        }
    }
    if !(min_x.is_finite() && max_x.is_finite() && min_y.is_finite() && max_y.is_finite()) {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "No pattern geometry",
            FontId::new(12.0, FontFamily::Proportional),
            muted(),
        );
        return;
    }
    let pad = (rect.width().min(rect.height()) * 0.07).clamp(6.0, 26.0);
    let inner = rect.shrink(pad);
    let span_x = (max_x - min_x).max(1.0) as f32;
    let span_y = (max_y - min_y).max(1.0) as f32;
    let scale = (inner.width() / span_x).min(inner.height() / span_y);
    let cx = ((min_x + max_x) * 0.5) as f32;
    let cy = ((min_y + max_y) * 0.5) as f32;
    let map = |point: PVec2| {
        Pos2::new(
            inner.center().x + (point.x as f32 - cx) * scale,
            inner.center().y - (point.y as f32 - cy) * scale,
        )
    };
    for (piece_index, piece) in pattern.pieces.iter().enumerate() {
        let color = piece_color(piece_index);
        let points: Vec<Pos2> = sample_path(&piece.outline, 10)
            .into_iter()
            .map(map)
            .collect();
        if points.len() < 3 {
            continue;
        }
        // Fill as a translucent fan from the outline centroid so curved and angled pieces stay
        // readable without depending on a specific triangulator.
        let mut center = Vec2::ZERO;
        for point in &points {
            center += point.to_vec2();
        }
        let center = Pos2::new(
            center.x / points.len() as f32,
            center.y / points.len() as f32,
        );
        for window in points.windows(2) {
            p.add(Shape::convex_polygon(
                vec![center, window[0], window[1]],
                alpha(color, 46),
                Stroke::NONE,
            ));
        }
        let mut loop_points = points.clone();
        loop_points.push(points[0]);
        p.add(Shape::line(
            loop_points,
            Stroke::new(if compact { 1.1_f32 } else { 1.8_f32 }, alpha(color, 235)),
        ));
        // Seam lines.
        for seam in &piece.seam_lines {
            for segment_id in &seam.segment_ids {
                let Some(segment_index) = piece.outline.segment_index(segment_id) else {
                    continue;
                };
                let start = piece
                    .outline
                    .segment_start(segment_index)
                    .unwrap_or(piece.outline.start);
                let sampled = sample_segment(&piece.outline.segments[segment_index], start, 18);
                for window in sampled.windows(2) {
                    p.line_segment(
                        [map(window[0]), map(window[1])],
                        Stroke::new(
                            if compact { 0.7_f32 } else { 1.1_f32 },
                            alpha(line_strong(), 190),
                        ),
                    );
                }
            }
        }
        if !compact {
            p.text(
                center,
                Align2::CENTER_CENTER,
                piece.id.to_uppercase(),
                FontId::new(11.0, FontFamily::Monospace),
                text(),
            );
        }
    }
    if show_sewing {
        let relation_colors = [brand(), success(), warning(), danger(), info()];
        for (relation_index, relation) in pattern.sewing.iter().enumerate() {
            let color = relation_colors[relation_index % relation_colors.len()];
            let piece_a = pattern
                .pieces
                .iter()
                .position(|piece| piece.id == relation.a.piece);
            let piece_b = pattern
                .pieces
                .iter()
                .position(|piece| piece.id == relation.b.piece);
            for (piece_index, seam_id) in [
                (piece_a, relation.a.seam.as_str()),
                (piece_b, relation.b.seam.as_str()),
            ] {
                let Some(piece_index) = piece_index else {
                    continue;
                };
                let seam_pts = seam_points(pattern, piece_index, seam_id);
                for window in seam_pts.windows(2) {
                    p.line_segment(
                        [map(window[0]), map(window[1])],
                        Stroke::new(if compact { 1.6_f32 } else { 3.2_f32 }, alpha(color, 240)),
                    );
                }
            }
        }
    }
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, line()),
        StrokeKind::Inside,
    );
}

fn draw_ai_uv(painter: &egui::Painter, rect: Rect, data: &GeneratedDesign, compact: bool) {
    let p = painter.with_clip_rect(rect);
    p.rect_filled(rect, CornerRadius::same(6), surface_2());
    let pad = if compact { 5.0 } else { 18.0 };
    let square = fit_rect_in(rect.shrink(pad), 1.0);
    p.rect_filled(
        square,
        0.0,
        crate::spectrum_tokens::dark::BACKGROUND_LAYER_2_COLOR,
    );
    for step in 1..4 {
        let t = step as f32 / 4.0;
        let color = alpha(crate::spectrum_tokens::base_color::WHITE, 22);
        let x = square.left() + square.width() * t;
        let y = square.top() + square.height() * t;
        p.line_segment(
            [Pos2::new(x, square.top()), Pos2::new(x, square.bottom())],
            Stroke::new(0.6_f32, color),
        );
        p.line_segment(
            [Pos2::new(square.left(), y), Pos2::new(square.right(), y)],
            Stroke::new(0.6_f32, color),
        );
    }
    let result = &data.flow.result;
    let layout = &data.retopo.uv_layout;
    let map_uv = |uv: [f64; 2]| {
        Pos2::new(
            square.left() + uv[0].clamp(0.0, 1.0) as f32 * square.width(),
            square.top() + (1.0 - uv[1].clamp(0.0, 1.0) as f32) * square.height(),
        )
    };
    for (triangle_index, triangle) in result.triangles.iter().enumerate() {
        let corner = triangle_uvs(layout, triangle_index, triangle);
        let piece_index = result
            .pieces
            .iter()
            .position(|piece| {
                triangle_index >= piece.triangle_range[0]
                    && triangle_index < piece.triangle_range[1]
            })
            .unwrap_or(0);
        let color = piece_color(piece_index);
        p.add(Shape::convex_polygon(
            vec![map_uv(corner[0]), map_uv(corner[1]), map_uv(corner[2])],
            alpha(color, if compact { 96 } else { 78 }),
            Stroke::new(if compact { 0.35_f32 } else { 0.65_f32 }, alpha(color, 190)),
        ));
    }
    if let Some(doc) = data.flow.pattern.uv_edit.as_ref() {
        for seam in &doc.manual_seams {
            let key = (seam[0].min(seam[1]), seam[0].max(seam[1]));
            'outer: for (triangle_index, triangle) in result.triangles.iter().enumerate() {
                let corner = triangle_uvs(layout, triangle_index, triangle);
                for k in 0..3 {
                    let va = triangle[k];
                    let vb = triangle[(k + 1) % 3];
                    if (va.min(vb), va.max(vb)) == key {
                        let (ua, ub) = if va == key.0 {
                            (corner[k], corner[(k + 1) % 3])
                        } else {
                            (corner[(k + 1) % 3], corner[k])
                        };
                        let pa = map_uv(ua);
                        let pb = map_uv(ub);
                        p.line_segment(
                            [pa, pb],
                            Stroke::new(if compact { 1.6_f32 } else { 3.0_f32 }, warning()),
                        );
                        p.circle_filled(pa, 2.5, warning());
                        p.circle_filled(pb, 2.5, warning());
                        break 'outer;
                    }
                }
            }
        }
    }
    p.rect_stroke(
        square,
        0.0,
        Stroke::new(1.0_f32, line_strong()),
        StrokeKind::Inside,
    );
    if !compact {
        let overlap = &data.uv_overlap;
        let (badge, badge_color, icon) = if overlap.overlap_free {
            ("Overlap-free", success(), "check")
        } else {
            ("Overlap detected", danger(), "triangle-alert")
        };
        let badge_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 10.0, rect.top() + 10.0),
            Vec2::new(146.0, 28.0),
        );
        p.rect_filled(badge_rect, CornerRadius::same(14), alpha(bg(), 235));
        p.rect_stroke(
            badge_rect,
            CornerRadius::same(14),
            Stroke::new(1.0_f32, alpha(badge_color, 120)),
            StrokeKind::Inside,
        );
        draw_icon(
            &p,
            Rect::from_center_size(
                Pos2::new(badge_rect.left() + 16.0, badge_rect.center().y),
                Vec2::splat(13.0),
            ),
            icon,
            badge_color,
            1.5,
        );
        p.text(
            Pos2::new(badge_rect.left() + 28.0, badge_rect.center().y),
            Align2::LEFT_CENTER,
            badge,
            FontId::new(11.5, FontFamily::Proportional),
            badge_color,
        );
        let info_text = format!(
            "{} island(s) | seam cuts {} | {:.1}% atlas coverage | {} overlapping pair(s)",
            data.retopo.uv_layout.island_count,
            data.retopo.uv_layout.seam_cut_edges,
            data.retopo.uv_layout.atlas_coverage * 100.0,
            overlap.overlapping_pairs
        );
        let info_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 10.0, rect.bottom() - 40.0),
            Vec2::new(rect.width() - 20.0, 28.0),
        );
        p.rect_filled(info_rect, CornerRadius::same(6), alpha(bg(), 225));
        p.text(
            Pos2::new(info_rect.left() + 10.0, info_rect.center().y),
            Align2::LEFT_CENTER,
            info_text,
            FontId::new(11.0, FontFamily::Monospace),
            text(),
        );
    }
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, line()),
        StrokeKind::Inside,
    );
}

fn draw_ai_texture(
    painter: &egui::Painter,
    rect: Rect,
    data: &GeneratedDesign,
    handle: Option<&TextureHandle>,
    compact: bool,
) {
    let p = painter.with_clip_rect(rect);
    p.rect_filled(rect, CornerRadius::same(6), surface_2());
    let pad = if compact { 4.0 } else { 16.0 };
    let square = fit_rect_in(rect.shrink(pad), 1.0);
    p.rect_filled(
        square,
        0.0,
        crate::spectrum_tokens::dark::BACKGROUND_BASE_COLOR,
    );
    if let Some(handle) = handle {
        p.image(
            handle.id(),
            square,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            crate::spectrum_tokens::base_color::WHITE,
        );
    } else {
        p.text(
            square.center(),
            Align2::CENTER_CENTER,
            "Baking texture...",
            FontId::new(13.0, FontFamily::Proportional),
            muted(),
        );
    }
    p.rect_stroke(
        square,
        0.0,
        Stroke::new(1.0_f32, line_strong()),
        StrokeKind::Inside,
    );
    if !compact {
        let swatch_size = Vec2::splat(18.0);
        let base_rect = Rect::from_min_size(
            Pos2::new(square.left() + 10.0, square.top() + 10.0),
            swatch_size,
        );
        let accent_rect = Rect::from_min_size(
            Pos2::new(square.left() + 34.0, square.top() + 10.0),
            swatch_size,
        );
        for (swatch, color) in [
            (base_rect, data.texture.base_color),
            (accent_rect, data.texture.accent_color),
        ] {
            p.rect_filled(
                swatch,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(color[0], color[1], color[2], 255),
            );
            p.rect_stroke(
                swatch,
                CornerRadius::same(4),
                Stroke::new(
                    1.0_f32,
                    alpha(crate::spectrum_tokens::base_color::WHITE, 180),
                ),
                StrokeKind::Inside,
            );
        }
        let badge_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 10.0, rect.bottom() - 40.0),
            Vec2::new((rect.width() - 20.0).min(590.0), 28.0),
        );
        p.rect_filled(badge_rect, CornerRadius::same(6), alpha(bg(), 230));
        p.rect_stroke(
            badge_rect,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, line()),
            StrokeKind::Inside,
        );
        p.text(
            Pos2::new(badge_rect.left() + 10.0, badge_rect.center().y),
            Align2::LEFT_CENTER,
            format!(
                "Baked {} | {} x {} | {:.1}% UV coverage | {} KB PNG",
                data.texture.pattern.label(),
                data.texture.width,
                data.texture.height,
                data.texture.covered_fraction * 100.0,
                data.texture.png_rgb.len() / 1024
            ),
            FontId::new(11.0, FontFamily::Monospace),
            text(),
        );
    }
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, line()),
        StrokeKind::Inside,
    );
}

fn ai_preview_content(
    ui: &mut Ui,
    rect: Rect,
    data: &GeneratedDesign,
    step_id: &str,
    texture_handle: Option<&TextureHandle>,
    preview_handle: Option<&TextureHandle>,
    export_dir: &str,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(8), bg());
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, line()),
        StrokeKind::Inside,
    );
    match step_id {
        "pattern" => draw_ai_pattern(&painter, rect, &data.flow.pattern, false, false),
        "sew" => draw_ai_pattern(&painter, rect, &data.flow.pattern, true, false),
        "simulate" | "retopo" => {
            let inner = rect.shrink(6.0);
            painter.rect_filled(
                inner,
                CornerRadius::same(6),
                crate::spectrum_tokens::dark::BACKGROUND_BASE_COLOR,
            );
            if let Some(handle) = preview_handle {
                let image_rect =
                    fit_rect_in(inner, AI_PREVIEW_SIZE[0] as f32 / AI_PREVIEW_SIZE[1] as f32);
                painter.image(
                    handle.id(),
                    image_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    crate::spectrum_tokens::base_color::WHITE,
                );
                if step_id == "retopo" {
                    let badge_rect = Rect::from_min_size(
                        Pos2::new(inner.left() + 12.0, inner.bottom() - 44.0),
                        Vec2::new((inner.width() - 24.0).min(640.0), 30.0),
                    );
                    painter.rect_filled(badge_rect, CornerRadius::same(6), alpha(bg(), 232));
                    painter.rect_stroke(
                        badge_rect,
                        CornerRadius::same(6),
                        Stroke::new(
                            1.0_f32,
                            alpha(crate::spectrum_tokens::dark::INFORMATIVE_VISUAL_COLOR, 150),
                        ),
                        StrokeKind::Inside,
                    );
                    draw_icon(
                        &painter,
                        Rect::from_center_size(
                            Pos2::new(badge_rect.left() + 16.0, badge_rect.center().y),
                            Vec2::splat(14.0),
                        ),
                        "graph",
                        crate::spectrum_tokens::dark::INFORMATIVE_VISUAL_COLOR,
                        1.5,
                    );
                    painter.text(
                        Pos2::new(badge_rect.left() + 30.0, badge_rect.center().y),
                        Align2::LEFT_CENTER,
                        format!(
                            "Retopo quad overlay | target {:.0} mm | mean {:.1} mm | {} quads | {:.0}% quads",
                            data.retopo.target_edge_mm.unwrap_or(0.0),
                            data.retopo.mean_edge_mm,
                            data.retopo.quads.len(),
                            data.retopo.quad_coverage() * 100.0
                        ),
                        FontId::new(11.0, FontFamily::Monospace),
                        text(),
                    );
                }
            } else {
                painter.text(
                    inner.center(),
                    Align2::CENTER_CENTER,
                    "Rendering real 3D preview...",
                    FontId::new(14.0, FontFamily::Proportional),
                    muted(),
                );
            }
        }
        "uv" => draw_ai_uv(&painter, rect, data, false),
        "texture" => draw_ai_texture(&painter, rect, data, texture_handle, false),
        "input" => {
            let mut y = rect.top() + 22.0;
            let x = rect.left() + 24.0;
            let width = rect.width() - 48.0;
            y += paint_wrapped(
                &painter,
                Pos2::new(x, y),
                width,
                "Parsed intent and source",
                17.0,
                text(),
            ) + 8.0;
            y += paint_wrapped(
                &painter,
                Pos2::new(x, y),
                width,
                &data.draft.understanding.summary,
                13.0,
                muted(),
            ) + 14.0;
            let fields: Vec<String> = data
                .draft
                .understanding
                .fields
                .iter()
                .map(|field| format!("{}: {}", field.field, field.value))
                .collect();
            y += paint_wrapped(
                &painter,
                Pos2::new(x, y),
                width,
                &fields.join("   |   "),
                13.0,
                text(),
            ) + 14.0;
            if let Some(trace) = &data.trace {
                y += paint_wrapped(
                    &painter,
                    Pos2::new(x, y),
                    width,
                    &format!(
                        "Sketch trace: {} | {} piece(s) | front+back sheet: {} | {} contour points -> {} simplified | {} x {} mm",
                        trace.format,
                        trace.piece_count,
                        if trace.front_back_sheet { "yes" } else { "no (mirrored back)" },
                        trace.contour_points,
                        trace.simplified_points,
                        trace.width_mm,
                        trace.height_mm
                    ),
                    12.5,
                    muted(),
                ) + 14.0;
            }
            let input_step = data.steps.iter().find(|step| step.id == "input");
            if let Some(step) = input_step {
                let metrics: Vec<String> = step
                    .metrics
                    .iter()
                    .map(|metric| format!("{}: {}", metric.label, metric.value))
                    .collect();
                let _ = paint_wrapped(
                    &painter,
                    Pos2::new(x, y),
                    width,
                    &metrics.join("   |   "),
                    12.0,
                    faint(),
                );
            }
            painter.rect_stroke(
                rect,
                CornerRadius::same(8),
                Stroke::new(1.0_f32, line()),
                StrokeKind::Inside,
            );
        }
        "export" => {
            let mut y = rect.top() + 22.0;
            let x = rect.left() + 24.0;
            let width = rect.width() - 48.0;
            y += paint_wrapped(
                &painter,
                Pos2::new(x, y),
                width,
                "Export package (textured mesh + quad retopo + pattern)",
                17.0,
                text(),
            ) + 10.0;
            let lines = [
                format!(
                    "retopo.obj + retopo.mtl + retopo_texture.png - {} quads, target {:.0} mm, mean {:.1} mm, UV {} island(s), overlap-free: {}.",
                    data.retopo.quads.len(),
                    data.retopo.target_edge_mm.unwrap_or(0.0),
                    data.retopo.mean_edge_mm,
                    data.retopo.uv_layout.island_count,
                    if data.uv_overlap.overlap_free { "yes" } else { "no" }
                ),
                format!(
                    "garment.obj + garment.mtl + garment_texture.png - {} simulated triangle(s), UVs and map_Kd fabric paint.",
                    data.flow.result.triangles.len()
                ),
                format!(
                    "garment.fbx - ASCII FBX 7.4 with UVs and RelativeFilename muslin_fabric_texture.png ({} bytes baked).",
                    data.texture.png_rgb.len()
                ),
                "garment.gltf / garment.glb - glTF 2.0 with embedded PNG baseColorTexture and sampler.".to_owned(),
                "pattern.muslin - validated pattern, sewing relations, and fit metadata.".to_owned(),
                format!(
                    "muslin_fabric_texture.png - {}x{} {} paint baked from the UV layout.",
                    data.texture.width,
                    data.texture.height,
                    data.texture.pattern.label()
                ),
            ];
            for line in lines {
                let line_height =
                    paint_wrapped(&painter, Pos2::new(x, y), width, &line, 12.5, muted());
                y += line_height + 8.0;
            }
            y += 4.0;
            let _ = paint_wrapped(
                &painter,
                Pos2::new(x, y),
                width,
                &format!(
                    "Target folder: {export_dir} (set in the inspector, then press Export to write these real files)."
                ),
                12.0,
                faint(),
            );
            painter.rect_stroke(
                rect,
                CornerRadius::same(8),
                Stroke::new(1.0_f32, line()),
                StrokeKind::Inside,
            );
        }
        _ => {}
    }
}

fn ai_thumb_strip(
    ui: &mut Ui,
    data: &GeneratedDesign,
    texture_handle: Option<&TextureHandle>,
    selected: &str,
    height: f32,
) -> Option<String> {
    let gap = 8.0;
    let width = ((ui.available_width() - gap * 2.0) / 3.0).max(80.0);
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (id, label, icon) in [
            ("pattern", "Pattern", "pen-line"),
            ("uv", "UV atlas", "box"),
            ("texture", "Texture", "media"),
        ] {
            let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, CornerRadius::same(6), surface_2());
            if response.hovered() {
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(6),
                    Stroke::new(1.0_f32, line_strong()),
                    StrokeKind::Inside,
                );
            }
            let active = selected == id;
            if active {
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(6),
                    Stroke::new(2.0_f32, brand()),
                    StrokeKind::Inside,
                );
            }
            let inner = rect.shrink(3.0);
            match id {
                "pattern" => draw_ai_pattern(&painter, inner, &data.flow.pattern, false, true),
                "uv" => draw_ai_uv(&painter, inner, data, true),
                _ => draw_ai_texture(&painter, inner, data, texture_handle, true),
            }
            let label_width = label.len() as f32 * 6.6 + 34.0;
            let chip = Rect::from_min_size(
                Pos2::new(rect.left() + 6.0, rect.top() + 6.0),
                Vec2::new(label_width, 22.0),
            );
            painter.rect_filled(chip, CornerRadius::same(6), alpha(bg(), 230));
            painter.rect_stroke(
                chip,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, if active { brand() } else { line() }),
                StrokeKind::Inside,
            );
            draw_icon(
                &painter,
                Rect::from_center_size(
                    Pos2::new(chip.left() + 13.0, chip.center().y),
                    Vec2::splat(12.0),
                ),
                icon,
                if active { brand() } else { muted() },
                1.5,
            );
            painter.text(
                Pos2::new(chip.left() + 24.0, chip.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::new(11.0, FontFamily::Proportional),
                if active { text() } else { muted() },
            );
            if response
                .on_hover_text(format!("Show {label} preview"))
                .clicked()
            {
                clicked = Some(id.to_owned());
            }
        }
    });
    clicked
}

fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()), 255)
}

/// Tab label for a view mode (used by the top toolbar chip and inspector badge).
fn view_mode_tab(mode: ViewMode) -> &'static str {
    match mode {
        ViewMode::Studio => "Studio",
        ViewMode::View3d => "3D Drape",
        ViewMode::View2d => "2D Pattern",
        ViewMode::Ai => "AI Studio",
    }
}

/// Paints one S2 button-like rectangle for the gallery focus sample.
#[allow(dead_code)]
fn painter_rect_button(ui: &Ui, rect: Rect, label: &str, enabled: bool, focused: bool) {
    let p = palette();
    let radius = CornerRadius::same(RADIUS_CONTROL as u8);
    let (fill, fg, border) = if enabled {
        (p.bg_accent_emphasis, p.fg_on_emphasis, p.bg_accent_emphasis)
    } else {
        (p.bg_disabled, p.fg_disabled, p.border_disabled)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(BORDER_DEFAULT, border),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font(TEXT_BODY_MEDIUM),
        fg,
    );
    if focused {
        paint_focus_ring(painter, rect, RADIUS_CONTROL);
    }
}

/// One gallery card body for the desktop Spectrum 2 gallery (`kind` selects the
/// component group; the order matches the card titles in `draw_spectrum_gallery`).
#[allow(dead_code)]
fn gallery_component(ui: &mut Ui, kind: usize) {
    match kind {
        0 => {
            ui.horizontal_wrapped(|ui| {
                action_button(ui, "play", "Simulate", true, true);
                action_button(ui, "download", "Export", false, true);
                action_button(ui, "trash-2", "Delete", false, false);
                action_button(ui, "play", "Disabled fill", true, false);
            });
        }
        1 => {
            ui.horizontal_wrapped(|ui| {
                icon_button(ui, "mouse-pointer-2", "Select", true, true);
                icon_button(ui, "hand", "Pan", false, true);
                icon_button(ui, "plus", "Add point", false, true);
                icon_button(ui, "scissors", "Seam", false, true);
                icon_button(ui, "save", "Save", false, false);
                icon_button(ui, "gear", "Settings", false, true);
            });
        }
        2 => {
            let mut wave = 0.42_f64;
            slider(ui, &mut wave, 0.0..=1.0, "Wind", 2);
            let mut steps = 60.0_f64;
            slider(ui, &mut steps, 1.0..=300.0, "Steps", 0);
            let mut bend = 0.8_f64;
            slider(ui, &mut bend, 0.0..=1.0, "Bend", 2);
        }
        3 => {
            let mut name = "Front panel".to_owned();
            field_label(ui, "Piece name");
            text_field(ui, &mut name, "Piece name");
            ui.add_space(SPACE_XS);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Nest gap (mm)")
                        .size(TEXT_CAPTION)
                        .color(muted()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut mm = 40.0_f64;
                    ui.add(
                        egui::DragValue::new(&mut mm)
                            .speed(1.0)
                            .range(0.0..=500.0)
                            .suffix(" mm"),
                    );
                });
            });
            ui.add_space(SPACE_XS);
            let mut fabric = 0usize;
            egui::ComboBox::from_id_salt("gallery-picker")
                .selected_text(["Cotton poplin", "Denim", "Silk"][fabric])
                .width(220.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut fabric, 0, "Cotton poplin");
                    ui.selectable_value(&mut fabric, 1, "Denim");
                    ui.selectable_value(&mut fabric, 2, "Silk");
                });
        }
        4 => {
            let mut tab = 0usize;
            let options = [
                (0usize, "2D Pattern"),
                (1usize, "3D Drape"),
                (2usize, "UV atlas"),
                (3usize, "Texture"),
            ];
            if let Some(picked) = tabs(ui, &options, tab) {
                tab = picked;
            }
            ui.label(
                RichText::new(format!("Selected tab: {}", options[tab].1))
                    .size(TEXT_CAPTION)
                    .color(muted()),
            );
        }
        5 => {
            let mut mode = 1usize;
            let options = [(0usize, "System"), (1usize, "Light"), (2usize, "Dark")];
            if let Some(picked) = segmented(ui, &options, mode) {
                mode = picked;
            }
            ui.label(
                RichText::new(format!("Selected segment: {}", options[mode].1))
                    .size(TEXT_CAPTION)
                    .color(muted()),
            );
        }
        6 => {
            let mut checked = true;
            checkbox(ui, &mut checked, "Show seam allowance");
            let mut off = false;
            let _ = switch(ui, &mut off, "Body collision");
            let mut on = true;
            let _ = switch(ui, &mut on, "Snap to grid");
        }
        7 => {
            ui.horizontal_wrapped(|ui| {
                pill(ui, "SIMULATED", success());
                pill(ui, "UNSAVED", warning());
                pill(ui, "ERROR", danger());
                pill(ui, "INFO", info());
                pill(ui, "NEUTRAL", muted());
            });
            ui.add_space(SPACE_XS);
            ui.horizontal_wrapped(|ui| {
                chip(ui, "layers", "Fabric · Cotton poplin");
                chip(ui, "graph", "312 triangles");
                chip(ui, "play", "Simulate");
            });
            ui.add_space(SPACE_XS);
            egui::Frame::new()
                .fill(surface_3())
                .stroke(Stroke::new(BORDER_DEFAULT, line()))
                .corner_radius(CornerRadius::same(RADIUS_SMALL as u8))
                .inner_margin(egui::Margin::symmetric(SPACE_SM as i8, SPACE_XS as i8))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Tooltip: Drag to orbit, scroll to zoom")
                            .size(TEXT_CAPTION)
                            .color(text()),
                    );
                });
        }
        8 => {
            let mut open = true;
            section_header(ui, "layers", "Layer stack", Some("2 layers"), &mut open);
            let mut closed = false;
            section_header(ui, "ruler", "Grading", Some("size table"), &mut closed);
            let mut plain = true;
            section_header(
                ui,
                "sparkles",
                "Design assistant",
                Some("offline"),
                &mut plain,
            );
        }
        9 => {
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(176.0, CONTROL_HEIGHT), Sense::hover());
            painter_rect_button(ui, rect, "Focused button", true, true);
            let (rect2, _) =
                ui.allocate_exact_size(Vec2::new(176.0, CONTROL_HEIGHT), Sense::hover());
            painter_rect_button(ui, rect2, "Secondary", false, false);
            ui.label(
                RichText::new("2 px indicator around the control, 2 px gap.")
                    .size(TEXT_CAPTION)
                    .color(muted()),
            );
        }
        10 => {
            ui.label(
                RichText::new("Title 20 px · medium")
                    .size(TEXT_TITLE_MEDIUM)
                    .strong()
                    .color(text()),
            );
            ui.label(
                RichText::new("Body 14 px · neutral-content-color-default")
                    .size(TEXT_BODY_MEDIUM)
                    .color(text()),
            );
            ui.label(
                RichText::new("Small 12 px · neutral-subdued-content-color-default")
                    .size(TEXT_CAPTION)
                    .color(muted()),
            );
            ui.monospace("Monospace 12 px · code");
            ui.add_space(SPACE_SM);
            ui.horizontal(|ui| {
                for step in [
                    SPACE_XS,
                    SPACE_SM,
                    SPACE_MD,
                    SPACE_LG,
                    SPACE_XL,
                    SPACE_XL * 2.0,
                ] {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(step), Sense::hover());
                    ui.painter().rect_filled(
                        r,
                        CornerRadius::same(RADIUS_SMALL as u8),
                        alpha(info(), 120),
                    );
                }
            });
            ui.label(
                RichText::new("spacing-75, -100, -200, -300, -400, -600")
                    .size(TEXT_CAPTION)
                    .color(muted()),
            );
        }
        _ => {
            ui.label(
                RichText::new("Muslin has no control for these S2 components, so they are not drawn: ColorArea, ColorSlider, ColorWheel, ColorSwatch, ColorField, DatePicker, Calendar, Meter, ProgressBar, ProgressCircle, Rating, TagGroup, TreeView, SelectBox, ListView, Breadcrumbs, AvatarGroup, CoachMark, IllustratedMessage, Toast/AlertDialog, TableView, Tooltip on all controls, DropZone, FloatingActionButton, SearchField, RadioGroup, Menu.")
                    .size(TEXT_CAPTION)
                    .color(muted()),
            );
        }
    }
}

fn piece_color(index: usize) -> Color32 {
    let p = palette();
    let colors = [p.accent_visual, p.fg_success, p.fg_attention, p.fg_accent];
    colors[index % colors.len()]
}

fn sample_path(path: &BezierPath, cubic_steps: usize) -> Vec<PVec2> {
    if path.segments.is_empty() {
        return Vec::new();
    }
    let mut points = vec![path.start];
    let mut cursor = path.start;
    for segment in &path.segments {
        match &segment.geometry {
            SegmentGeometry::Line { to } => {
                points.push(*to);
                cursor = *to;
            }
            SegmentGeometry::Cubic { c1, c2, to } => {
                for step in 1..=cubic_steps {
                    let t = step as f64 / cubic_steps as f64;
                    let mt = 1.0 - t;
                    let p = PVec2::new(
                        mt * mt * mt * cursor.x
                            + 3.0 * mt * mt * t * c1.x
                            + 3.0 * mt * t * t * c2.x
                            + t * t * t * to.x,
                        mt * mt * mt * cursor.y
                            + 3.0 * mt * mt * t * c1.y
                            + 3.0 * mt * t * t * c2.y
                            + t * t * t * to.y,
                    );
                    points.push(p);
                }
                cursor = *to;
            }
        }
    }
    if path.closed {
        points.push(path.start);
    }
    points
}

fn sample_segment(segment: &PathSegment, start: PVec2, steps: usize) -> Vec<PVec2> {
    match &segment.geometry {
        SegmentGeometry::Line { to } => vec![start, *to],
        SegmentGeometry::Cubic { c1, c2, to } => {
            let mut points = Vec::with_capacity(steps + 1);
            points.push(start);
            for step in 1..=steps {
                let t = step as f64 / steps as f64;
                let mt = 1.0 - t;
                points.push(PVec2::new(
                    mt * mt * mt * start.x
                        + 3.0 * mt * mt * t * c1.x
                        + 3.0 * mt * t * t * c2.x
                        + t * t * t * to.x,
                    mt * mt * mt * start.y
                        + 3.0 * mt * mt * t * c1.y
                        + 3.0 * mt * t * t * c2.y
                        + t * t * t * to.y,
                ));
            }
            points
        }
    }
}

fn seam_points(pattern: &Pattern, piece_idx: usize, seam_id: &str) -> Vec<PVec2> {
    let Some(piece) = pattern.pieces.get(piece_idx) else {
        return Vec::new();
    };
    let Some(seam) = piece.seam_lines.iter().find(|seam| seam.id == seam_id) else {
        return Vec::new();
    };
    let mut out: Vec<PVec2> = Vec::new();
    for segment_id in &seam.segment_ids {
        let Some(segment_idx) = piece.outline.segment_index(segment_id) else {
            continue;
        };
        let start = piece
            .outline
            .segment_start(segment_idx)
            .unwrap_or(piece.outline.start);
        let pts = sample_segment(&piece.outline.segments[segment_idx], start, 20);
        if out.is_empty() {
            out.extend(pts);
        } else {
            out.extend(pts.into_iter().skip(1));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_seam(
    painter: &egui::Painter,
    app: &MuslinApp,
    rect: Rect,
    pattern: &Pattern,
    piece_idx: usize,
    seam_id: &str,
    color: Color32,
    width: f32,
) {
    let pts: Vec<Pos2> = seam_points(pattern, piece_idx, seam_id)
        .iter()
        .map(|&p| app.world_to_screen(rect, p))
        .collect();
    if pts.len() >= 2 {
        painter.add(Shape::line(pts, Stroke::new(width, color)));
    }
}

fn stroke_polyline_dashed(painter: &egui::Painter, points: &[Pos2], stroke: Stroke, dashed: bool) {
    if points.len() < 2 {
        return;
    }
    if !dashed {
        painter.add(Shape::line(points.to_vec(), stroke));
        return;
    }
    let dash = 5.0_f32;
    let gap = 4.0_f32;
    for pair in points.windows(2) {
        let a = pair[0];
        let b = pair[1];
        let length = a.distance(b);
        if length <= 0.01 {
            continue;
        }
        let dir = (b - a) / length;
        let mut pos = 0.0_f32;
        while pos < length {
            let end = (pos + dash).min(length);
            painter.line_segment([a + dir * pos, a + dir * end], stroke);
            pos += dash + gap;
        }
    }
    let _ = distance_point_to_segment;
}

fn perform_rig_action(
    result: &mut SimulationResult,
    form: &RigForm,
    action: RigAction,
) -> Result<String, String> {
    if result.rig.is_none() {
        if result.frames.len() < 2 {
            return Err("result has no rig and fewer than two captured frames".to_owned());
        }
        result.rig = Some(muslin_core::generate_rig(result));
    }
    let message = {
        let rig = result.rig.as_mut().expect("rig ensured");
        match action {
            RigAction::UpdateJoint => {
                let index = form.selected_joint.min(rig.joints.len().saturating_sub(1));
                let old_name = rig.joints[index].name.clone();
                let new_name = if form.joint_name.trim().is_empty() {
                    old_name.clone()
                } else {
                    form.joint_name.trim().to_owned()
                };
                if new_name != old_name {
                    rename_joint(rig, &old_name, &new_name).map_err(|err| err.to_string())?;
                }
                let current = rig.joints[index].rest_position_m;
                let desired = [form.x, form.y, form.z];
                if current
                    .iter()
                    .zip(desired.iter())
                    .any(|(a, b)| (a - b).abs() > 1e-9)
                {
                    move_joint(rig, &new_name, desired).map_err(|err| err.to_string())?;
                }
                if rig.joints[index].parent != form.parent {
                    set_joint_parent(rig, &new_name, form.parent).map_err(|err| err.to_string())?;
                }
                format!("Updated joint [{index}] '{new_name}'")
            }
            RigAction::AddJoint => {
                let base = if form.joint_name.trim().is_empty() {
                    format!("joint_{}", rig.joints.len())
                } else {
                    form.joint_name.trim().to_owned()
                };
                let mut name = base.clone();
                let mut suffix = 2usize;
                while rig.joints.iter().any(|joint| joint.name == name) {
                    name = format!("{base}_{suffix}");
                    suffix += 1;
                }
                let index = add_joint(rig, &name, form.parent, [form.x, form.y, form.z])
                    .map_err(|err| err.to_string())?;
                format!("Added joint [{index}] '{name}'")
            }
            RigAction::RemoveJoint => {
                let index = form.selected_joint.min(rig.joints.len().saturating_sub(1));
                let name = rig.joints[index].name.clone();
                remove_joint(rig, index).map_err(|err| err.to_string())?;
                format!("Removed joint [{index}] '{name}' and remapped skin and clips")
            }
            RigAction::AddIk => {
                let index = form.selected_joint.min(rig.joints.len().saturating_sub(1));
                let joint = rig.joints[index].name.clone();
                let base = if form.handle_id.trim().is_empty() {
                    format!("ik_{}", rig.ik_handles.len() + 1)
                } else {
                    form.handle_id.trim().to_owned()
                };
                let mut id = base.clone();
                let mut suffix = 2usize;
                while rig.ik_handles.iter().any(|handle| handle.id == id) {
                    id = format!("{base}_{suffix}");
                    suffix += 1;
                }
                let handle = add_ik_handle(
                    rig,
                    &id,
                    &joint,
                    [form.target_x, form.target_y, form.target_z],
                    None,
                )
                .map_err(|err| err.to_string())?;
                format!(
                    "Added IK handle '{}' on {} chain root {}",
                    handle.id, joint, handle.chain_root
                )
            }
            RigAction::SolveIk => {
                let id = if form.selected_handle.trim().is_empty() {
                    rig.ik_handles
                        .last()
                        .map(|handle| handle.id.clone())
                        .ok_or_else(|| "Add an IK handle first".to_owned())?
                } else {
                    form.selected_handle.clone()
                };
                let clip = apply_ik_handle(rig, &id, None).map_err(|err| err.to_string())?;
                format!("Solved IK handle '{id}' into clip '{clip}'")
            }
            RigAction::Retarget => {
                let source = template_rig(rig);
                let clip_name = if form.target_clip.trim().is_empty() {
                    None
                } else {
                    Some(form.target_clip.trim())
                };
                let clip = retarget_clip(&source, &form.source_clip, rig, clip_name)
                    .map_err(|err| err.to_string())?;
                format!(
                    "Retargeted '{}' as '{}' ({} tracks)",
                    form.source_clip,
                    clip.name,
                    clip.tracks.len()
                )
            }
            RigAction::CreateClip => {
                let name = if form.new_clip_name.trim().is_empty() {
                    "authored"
                } else {
                    form.new_clip_name.trim()
                };
                create_clip(rig, name, &[0.0, 0.5]).map_err(|err| err.to_string())?;
                format!("Created clip '{name}' with keys [0.000, 0.500] s")
            }
            RigAction::DeleteClip => {
                let name = form.clip_name.trim().to_owned();
                delete_clip(rig, &name).map_err(|err| err.to_string())?;
                format!("Deleted clip '{name}'")
            }
            RigAction::SetKey => {
                let clip = clip_for_authoring(rig, form);
                let joint = rig
                    .joints
                    .get(form.key_joint.min(rig.joints.len().saturating_sub(1)))
                    .map(|joint| joint.name.clone())
                    .ok_or_else(|| "rig has no joints".to_owned())?;
                set_clip_key(
                    rig,
                    &clip,
                    &joint,
                    form.key_time,
                    [form.key_qx, form.key_qy, form.key_qz, form.key_qw],
                    None,
                )
                .map_err(|err| err.to_string())?;
                format!(
                    "Keyed joint '{joint}' at {:.3} s in clip '{clip}'",
                    form.key_time
                )
            }
            RigAction::DeleteKey => {
                let clip = clip_for_authoring(rig, form);
                let index = delete_clip_key(rig, &clip, form.delete_key_time)
                    .map_err(|err| err.to_string())?;
                format!(
                    "Deleted key [{index}] at {:.3} s from clip '{clip}'",
                    form.delete_key_time
                )
            }
            RigAction::SetEasing => {
                let clip = clip_for_authoring(rig, form);
                let easing = ClipEasing::from_name(&form.key_easing)
                    .ok_or_else(|| format!("unknown easing '{}'", form.key_easing))?;
                let index = set_clip_easing(rig, &clip, form.easing_time, easing)
                    .map_err(|err| err.to_string())?;
                format!(
                    "Set easing {} on key [{index}] at {:.3} s in clip '{clip}'",
                    easing.as_str(),
                    form.easing_time
                )
            }
            RigAction::ExportGlb
            | RigAction::ExportRigJson
            | RigAction::OpenRigJson
            | RigAction::ResetWeights
            | RigAction::UndoWeights => String::new(),
        }
    };
    result.validate().map_err(|err| err.to_string())?;
    Ok(message)
}

/// Build a second template rig with the same joint names but slightly shorter proportions, so the
/// editor can demonstrate retargeting a clip from one rig to another.
fn template_rig(rig: &RigData) -> RigData {
    second_rig(rig)
}

fn apply_demo_layer_settings(settings: &mut AppSimSettings) {
    let fabrics = [
        FabricKind::CottonPoplin,
        FabricKind::Wool,
        FabricKind::Denim,
        FabricKind::KnitJersey,
    ];
    let scales = [1.0, 1.4, 1.8, 1.2];
    for (index, setting) in settings.layer_settings.iter_mut().enumerate() {
        setting.fabric = Some(fabrics[index % fabrics.len()]);
        setting.pressure_scale = scales[index % scales.len()];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> MuslinApp {
        MuslinApp::new(None, false)
    }

    #[test]
    fn ai_demo_mapping_and_offline_generation_export_work() {
        assert_eq!(ai_step_for_demo("generate"), "texture");
        assert_eq!(ai_step_for_demo("generate-retopo"), "retopo");
        assert_eq!(ai_step_for_demo("generate-pattern"), "pattern");
        let mut app = test_app();
        app.headless = true;
        let headless = HeadlessSettings {
            ui_demo: Some("generate-retopo".to_owned()),
            steps: Some(4),
            ..HeadlessSettings::default()
        };
        app.prepare_headless(1440, 900, ViewMode::Studio, FrameSelect::Last, &headless)
            .unwrap();
        assert_eq!(app.mode, ViewMode::Ai);
        assert_eq!(app.ai_step, "retopo");
        let generated = app.ai_generated.as_ref().expect("generated data");
        assert!(!generated.retopo.quads.is_empty());
        assert!(generated.uv_overlap.overlap_free);
        assert!(generated.texture.png_rgb.len() > 200);
        assert!(app.pattern.validate().is_ok());
        assert!(app.result.is_some());
        let dir = std::env::temp_dir().join(format!("muslin-v20-ai-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        app.ai_export_dir = dir.display().to_string();
        let message = app.export_ai_outputs().unwrap();
        assert!(message.contains("Exported 11 files"), "{message}");
        for name in [
            "pattern.muslin",
            "retopo.obj",
            "retopo.mtl",
            "retopo_texture.png",
            "garment.obj",
            "garment.mtl",
            "garment_texture.png",
            "garment.fbx",
            "garment.gltf",
            "garment.glb",
            "muslin_fabric_texture.png",
        ] {
            assert!(
                dir.join(name).is_file(),
                "missing {}",
                dir.join(name).display()
            );
        }
        let retopo_obj = std::fs::read_to_string(dir.join("retopo.obj")).unwrap();
        assert!(retopo_obj.contains("vt "));
        assert!(retopo_obj.contains("mtllib retopo.mtl"));
        let mtl = std::fs::read_to_string(dir.join("retopo.mtl")).unwrap();
        assert!(mtl.contains("map_Kd retopo_texture.png"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_formats_parse_and_reject_unknown() {
        for (text, expected) in [
            ("obj", ExportFormat::Obj),
            ("retopo", ExportFormat::Retopo),
            ("fbx", ExportFormat::Fbx),
            ("fbx-binary", ExportFormat::FbxBinary),
            ("gltf", ExportFormat::Gltf),
            ("glb", ExportFormat::Glb),
            ("textured-obj", ExportFormat::TexturedObj),
            ("textured-gltf", ExportFormat::TexturedGltf),
            ("textured-glb", ExportFormat::TexturedGlb),
            ("obj-frames", ExportFormat::ObjFrames),
            ("animation-cache", ExportFormat::AnimationCache),
        ] {
            assert_eq!(text.parse::<ExportFormat>().unwrap(), expected);
            assert!(expected.hint().contains("path") || expected.hint().contains("folder"));
            assert!(!expected.label().is_empty());
        }
        assert!("stl".parse::<ExportFormat>().is_err());
    }

    #[test]
    fn dragging_tack_and_pleat_handles_updates_the_pattern() {
        let mut app = test_app();
        app.pattern = create_pattern(TemplateKind::Layered, None);
        app.history = vec![app.pattern.clone()];
        app.history_index = 0;
        let tack_handle = DragHandle {
            kind: DragKind::TackA,
            index: 0,
            line: 0,
        };
        let tack_before = app.pattern.tacks[0].at_a;
        let target = PVec2::new(tack_before.x + 25.0, tack_before.y + 15.0);
        let message = app.update_handle_world(tack_handle, target).unwrap();
        assert!(message.contains("Moved tack"), "{message}");
        assert_eq!(app.pattern.tacks[0].at_a, target);

        let pleat_handle = DragHandle {
            kind: DragKind::PleatEnd,
            index: 0,
            line: 0,
        };
        let pleat_before = app.pattern.pleats[0].end;
        let pleat_target = PVec2::new(pleat_before.x - 12.0, pleat_before.y + 30.0);
        let message = app.update_handle_world(pleat_handle, pleat_target).unwrap();
        assert!(message.contains("Moved pleat"), "{message}");
        assert_eq!(app.pattern.pleats[0].end, pleat_target);

        app.pattern = create_pattern(TemplateKind::Panel, None);
        app.history = vec![app.pattern.clone()];
        app.history_index = 0;
        add_dart(
            &mut app.pattern,
            "panel",
            "d1",
            "Dart",
            PVec2::new(0.0, 120.0),
            PVec2::new(-15.0, 280.0),
            PVec2::new(15.0, 280.0),
        )
        .unwrap();
        let apex_handle = DragHandle {
            kind: DragKind::DartApex,
            index: 0,
            line: 0,
        };
        let apex_target = PVec2::new(0.0, 140.0);
        let message = app.update_handle_world(apex_handle, apex_target).unwrap();
        assert!(message.contains("Moved dart"), "{message}");
        let dart = app.pattern.pieces[0].internal_lines[0].dart.unwrap();
        assert!(dart.apex.distance(apex_target) < 1e-6);
        let leg_handle = DragHandle {
            kind: DragKind::DartLegA,
            index: 0,
            line: 0,
        };
        let leg_target = PVec2::new(-22.0, 270.0);
        let message = app.update_handle_world(leg_handle, leg_target).unwrap();
        assert!(message.contains("Moved dart"), "{message}");
        let dart = app.pattern.pieces[0].internal_lines[0].dart.unwrap();
        assert!(dart.leg_a.distance(leg_target) < 1e-6);
        assert!(app.pattern.validate().is_ok());

        // Restore the layered pattern for the remaining tack handle checks.
        app.pattern = create_pattern(TemplateKind::Layered, None);
        app.history = vec![app.pattern.clone()];
        app.history_index = 0;
        let line_start = DragHandle {
            kind: DragKind::TackLineStart,
            index: 0,
            line: 0,
        };
        let line_before = app.pattern.tacks[0].target.clone();
        let moved = app
            .update_handle_world(line_start, PVec2::new(10.0, 20.0))
            .unwrap();
        assert!(moved.contains("Moved tack"), "{moved}");
        match (&line_before, &app.pattern.tacks[0].target) {
            (TackTarget::Line { start: old, .. }, TackTarget::Line { start: new, .. }) => {
                assert_ne!(old, new);
                assert_eq!(*new, PVec2::new(10.0, 20.0));
            }
            _ => panic!("expected line tack target"),
        }
    }

    #[test]
    fn editor_settings_reach_sim_config() {
        let mut app = test_app();
        app.settings.avatar_measurements = Some(AvatarMeasurements {
            height_cm: 184.0,
            chest_cm: 104.0,
            waist_cm: 88.0,
            hip_cm: 106.0,
        });
        app.settings.pose_blend = Some(PoseBlend {
            from: BodyPose::APose,
            to: BodyPose::TPose,
            t: 0.4,
        });
        app.settings
            .piece_fabrics
            .insert("front".to_owned(), FabricKind::Silk);
        app.settings.pressure_mode = PressureMode::Implicit;
        app.settings.solver = SolverKind::Xpbd;
        let config = app.sim_config_for(&app.pattern);
        assert_eq!(config.avatar_measurements, app.settings.avatar_measurements);
        assert_eq!(config.pose_blend, app.settings.pose_blend);
        assert_eq!(
            config.piece_fabrics.get("front").copied(),
            Some(FabricKind::Silk)
        );
        assert_eq!(config.pressure_mode, PressureMode::Implicit);
        assert_eq!(config.solver, SolverKind::Xpbd);
    }

    #[test]
    fn editor_exports_all_formats() {
        let mut app = test_app();
        app.pattern = create_pattern(TemplateKind::Panel, None);
        let mut config = app.sim_config_for(&app.pattern);
        config.steps = 3;
        config.spacing_mm = 60.0;
        config.substeps = 1;
        config.iterations = 2;
        let result = simulate_with_frames(&app.pattern, &config, 1, |_| {}).unwrap();
        assert!(!result.frames.is_empty());
        app.result = Some(result);

        let dir =
            std::env::temp_dir().join(format!("muslin-editor-export-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let outputs = [
            (ExportFormat::Obj, dir.join("mesh.obj")),
            (ExportFormat::Retopo, dir.join("retopo.obj")),
            (ExportFormat::Gltf, dir.join("mesh.gltf")),
            (ExportFormat::Glb, dir.join("mesh.glb")),
            (ExportFormat::ObjFrames, dir.join("frames")),
            (ExportFormat::AnimationCache, dir.join("cache.json")),
        ];
        for (format, path) in outputs {
            let message = app.export_to(format, &path).unwrap();
            assert!(!message.is_empty());
            assert!(path.exists(), "missing export {}", path.display());
        }
        let frame_count = std::fs::read_dir(dir.join("frames")).unwrap().count();
        assert!(frame_count >= 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio_settings_map_to_render_settings_and_camera_controls() {
        let mut app = test_app();
        app.pattern = create_pattern(TemplateKind::Panel, None);
        let mut config = app.sim_config_for(&app.pattern);
        config.steps = 3;
        config.spacing_mm = 60.0;
        config.substeps = 1;
        config.iterations = 2;
        let result = simulate_with_frames(&app.pattern, &config, 1, |_| {}).unwrap();
        app.result = Some(result);
        app.selected_piece = Some(0);
        app.settings.fabric = FabricKind::Denim;
        app.lighting = LightingPreset::Dusk;
        app.background = BackgroundStyle::Clean;
        app.floor_style = FloorStyle::Plain;
        app.show_selection = true;
        app.show_seams = true;
        app.show_pins = true;
        app.show_tacks = true;
        app.show_collision = true;
        app.show_wireframe = true;
        app.show_measurements = true;
        let settings = app.viewport_settings([320, 400]);
        assert_eq!(settings.fabric, Some(FabricKind::Denim));
        assert_eq!(settings.lighting, LightingPreset::Dusk);
        assert_eq!(settings.background, BackgroundStyle::Clean);
        assert_eq!(settings.floor_style, FloorStyle::Plain);
        assert!(settings.show_selection && settings.show_seams && settings.show_pins);
        assert!(settings.show_tacks && settings.show_collision && settings.show_wireframe);
        assert_eq!(settings.selected_piece, Some(0));

        app.camera = Camera::preset(CameraPreset::Front);
        app.fit_camera_to_garment(1.0);
        assert!(app.camera.distance_m > 0.4);
        assert!(!app.fit_to_garment);
        app.focus_selected_piece(1.0);
        assert!(app.status_message.contains("focused"));

        let headless = HeadlessSettings {
            camera_preset: Some(CameraPreset::Side),
            orthographic: Some(true),
            lighting: Some(LightingPreset::Neutral),
            background: Some(BackgroundStyle::Studio),
            floor_style: Some(FloorStyle::Grid),
            overlays: Some(vec!["seams".to_owned(), "wireframe".to_owned()]),
            selected_piece: Some(0),
            steps: Some(2),
            ..HeadlessSettings::default()
        };
        app.prepare_headless(320, 400, ViewMode::View3d, FrameSelect::Last, &headless)
            .unwrap();
        assert_eq!(app.camera.yaw_deg, 90.0);
        assert!(app.camera.orthographic);
        assert_eq!(app.lighting, LightingPreset::Neutral);
        assert!(!app.show_selection && app.show_seams && !app.show_pins);
        assert!(app.show_wireframe && !app.show_measurements);
    }

    #[test]
    fn grading_panel_table_nest_grade_and_export_all_sizes() {
        let mut app = test_app();
        app.headless = true;
        let table = measurement_table();
        assert_eq!(table.len(), 6);
        assert_eq!(table.first().map(|r| r.label.as_str()), Some("XS"));
        assert_eq!(table.last().map(|r| r.label.as_str()), Some("XXL"));
        assert!(table.windows(2).all(|w| w[0].bust_cm < w[1].bust_cm));
        app.pattern = create_pattern(TemplateKind::Tshirt, None);
        app.history = vec![app.pattern.clone()];
        app.history_index = 0;
        let pieces = app.pattern.pieces.len();
        let message = app
            .apply_grade_nest(GradeSize::M, &GradeSize::ALL, 40.0)
            .unwrap();
        assert!(message.contains("6 sizes"), "{message}");
        assert_eq!(app.pattern.pieces.len(), pieces * 6);
        assert!(app.pattern.validate().is_ok());
        assert!(app.grade_source.is_some());
        let graded = app
            .apply_grade_to_size(GradeSize::M, GradeSize::Xxl)
            .unwrap();
        assert!(graded.contains("XXL"), "{graded}");
        assert_eq!(app.pattern.pieces.len(), pieces);

        let dir = std::env::temp_dir().join(format!("muslin-v19-grading-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        app.grade_export_path = dir.join("graded").display().to_string();
        let message = app.export_graded_sizes(GradeSize::M).unwrap();
        assert!(message.contains("12 graded files"), "{message}");
        for size in GradeSize::ALL {
            for ext in ["svg", "dxf"] {
                let path = dir.join(format!("graded-{}.{ext}", size.label()));
                assert!(path.exists(), "missing {}", path.display());
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(
                    text.to_ascii_lowercase().contains("muslin"),
                    "no muslin payload in {}",
                    path.display()
                );
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dart_and_pleat_controls_update_the_pattern() {
        let mut app = test_app();
        app.headless = true;
        app.pattern = create_pattern(TemplateKind::Panel, None);
        app.history = vec![app.pattern.clone()];
        app.history_index = 0;
        app.selected_piece = Some(0);
        let message = app.add_default_dart_at_selected().unwrap();
        assert!(message.contains("Placed dart"), "{message}");
        let dart = app.pattern.pieces[0]
            .internal_lines
            .iter()
            .find(|line| line.dart.is_some())
            .and_then(|line| line.dart)
            .expect("dart placed");
        move_dart(&mut app.pattern, "panel", "dart-1", 10.0, -15.0).unwrap();
        let moved = app.pattern.pieces[0]
            .internal_lines
            .iter()
            .find(|line| line.id == "dart-1")
            .and_then(|line| line.dart)
            .unwrap();
        assert!((moved.apex.x - dart.apex.x - 10.0).abs() < 1e-6);
        resize_dart(&mut app.pattern, "panel", "dart-1", Some(30.0), Some(120.0)).unwrap();
        let resized = app.pattern.pieces[0]
            .internal_lines
            .iter()
            .find(|line| line.id == "dart-1")
            .and_then(|line| line.dart)
            .unwrap();
        assert!((resized.intake_mm() - 30.0).abs() < 1e-6);
        assert!((resized.length_mm() - 120.0).abs() < 1e-6);
        rotate_dart(&mut app.pattern, "panel", "dart-1", 15.0).unwrap();
        remove_dart(&mut app.pattern, "panel", "dart-1").unwrap();

        add_pleat(
            &mut app.pattern,
            Pleat {
                id: "pleat-1".to_owned(),
                name: "Test pleat".to_owned(),
                piece: "panel".to_owned(),
                start: PVec2::new(0.0, 80.0),
                end: PVec2::new(0.0, 320.0),
                width_mm: 40.0,
                depth_mm: 15.0,
                kind: PleatKind::Knife,
                count: 3,
                spacing_mm: 0.0,
                fold_direction: 1,
            },
        )
        .unwrap();
        move_pleat(&mut app.pattern, "pleat-1", 12.0, -8.0).unwrap();
        resize_pleat(&mut app.pattern, "pleat-1", Some(60.0), Some(22.0)).unwrap();
        set_pleat_spacing(&mut app.pattern, "pleat-1", 25.0).unwrap();
        set_pleat_fold(&mut app.pattern, "pleat-1", PleatKind::Box, 1).unwrap();
        let pleat = &app.pattern.pleats[0];
        assert!((pleat.start.x - 12.0).abs() < 1e-6);
        assert!((pleat.end.y - 312.0).abs() < 1e-6);
        assert!((pleat.width_mm - 60.0).abs() < 1e-6);
        assert!((pleat.depth_mm - 22.0).abs() < 1e-6);
        assert!((pleat.spacing_mm - 25.0).abs() < 1e-6);
        assert_eq!(pleat.kind, PleatKind::Box);
        assert!(app.pattern.validate().is_ok());
    }

    #[test]
    fn motion_import_apply_to_rig_and_blend_use_transport() {
        let mut app = test_app();
        app.headless = true;
        let pattern = create_pattern(TemplateKind::Panel, None);
        app.pattern = pattern.clone();
        app.history = vec![pattern.clone()];
        app.history_index = 0;
        app.selected_piece = Some(0);
        let mut config = app.sim_config_for(&pattern);
        config.steps = 4;
        config.spacing_mm = 90.0;
        config.substeps = 1;
        config.iterations = 2;
        config.rig_animation = true;
        let result = simulate_with_frames(&pattern, &config, 1, |_| {}).unwrap();
        assert!(!result.frames.is_empty());
        app.result = Some(result);
        if app.result.as_ref().is_some_and(|r| r.rig.is_none()) {
            let mut result = app.result.take().unwrap();
            result.rig = Some(generate_rig(&result));
            app.result = Some(result);
        }
        app.motion_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/motion/walk.bvh")
            .display()
            .to_string();
        app.motion_speed = 2.0;
        app.motion_sample_fps = 30.0;
        let imported = app.load_motion_clip_from_path().unwrap();
        assert!(imported.contains("walk"), "{imported}");
        assert!(app
            .motion_clip
            .as_ref()
            .is_some_and(|c| c.source_joint_count >= 10));
        app.motion_clip_name = "walk_mocap".to_owned();
        let applied = app.apply_loaded_motion_to_rig().unwrap();
        assert!(applied.contains("walk_mocap"), "{applied}");
        assert_eq!(app.motion_selected_rig_clip, "walk_mocap");
        let rig = app
            .result
            .as_ref()
            .and_then(|r| r.rig.as_ref())
            .expect("rig present");
        let clip = rig
            .clips
            .iter()
            .find(|clip| clip.name == "walk_mocap")
            .expect("applied clip");
        let duration = clip.times_s.last().copied().unwrap_or(0.0);
        assert!(
            duration > 0.2 && duration < 1.0,
            "retimed duration {duration}"
        );
        assert!(
            clip.tracks.len() >= 5,
            "mapped tracks {}",
            clip.tracks.len()
        );
        assert!(app.selected_motion_clip().is_some());

        // Blend the procedural walk clip with the imported mocap clip.
        app.motion_blend_a = "walk".to_owned();
        app.motion_blend_b = "walk_mocap".to_owned();
        app.motion_blend_weight = 0.5;
        app.motion_blend_name = "walk_blend".to_owned();
        let blended = app.blend_rig_clips_now().unwrap();
        assert!(blended.contains("walk_blend"), "{blended}");
        assert_eq!(app.motion_selected_rig_clip, "walk_blend");
        let rig = app
            .result
            .as_ref()
            .and_then(|r| r.rig.as_ref())
            .expect("rig present");
        let clip = rig
            .clips
            .iter()
            .find(|clip| clip.name == "walk_blend")
            .expect("blended clip");
        assert!(!clip.tracks.is_empty());
        assert!(clip.times_s.len() >= 2);
        app.motion_time_s = 0.1;
        app.playing = true;
        let ctx = egui::Context::default();
        app.tick_playback(&ctx);
        assert!(app.playing);
    }

    fn selection_test_app(kind: TemplateKind) -> MuslinApp {
        let mut app = MuslinApp::new(None, false);
        app.headless = true;
        app.pattern = create_pattern(kind, None);
        app.history = vec![app.pattern.clone()];
        app.history_index = 0;
        app.mode = ViewMode::View2d;
        app.canvas_rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(1000.0, 700.0));
        app.view.center = PVec2::zero();
        app.view.zoom = 0.5;
        app.view.initialized = true;
        app.selected_piece = Some(0);
        app
    }

    fn rotate_world(p: PVec2, pivot: PVec2, deg: f64) -> PVec2 {
        let a = deg.to_radians();
        let (sin, cos) = a.sin_cos();
        let (rx, ry) = (p.x - pivot.x, p.y - pivot.y);
        PVec2::new(pivot.x + rx * cos - ry * sin, pivot.y + rx * sin + ry * cos)
    }

    #[test]
    fn desktop_selection_rotates_and_moves_points_with_one_undo_step_each() {
        let mut app = selection_test_app(TemplateKind::Panel);
        let rect = app.canvas_rect;
        let piece = app.pattern.pieces[0].clone();
        let start = piece.outline.start;
        let first_end = piece.outline.segments[0].geometry.to();
        let history_before = app.history.len();

        // Shift+click both outline points: selected, no edit, no history entry.
        for world in [start, first_end] {
            let pos = app.world_to_screen(rect, world);
            app.toggle_selection_at(pos);
        }
        assert_eq!(
            app.selection.len(),
            2,
            "two points selected: {:?}",
            app.selection
        );
        assert_eq!(
            app.history.len(),
            history_before,
            "selection is not an edit"
        );
        assert_eq!(
            app.pattern, app.history[0],
            "selection does not change the pattern"
        );
        assert!(app
            .selection
            .iter()
            .all(|it| matches!(it, SelectionItem::Point { .. })));

        // Rotation knob drag: +40 degrees around the selection centre.
        let (centre_screen, knob_screen, pivot) = app
            .selection_handle_screen(rect)
            .expect("selection handles");
        assert!(
            (knob_screen.y - (centre_screen.y - 44.0)).abs() < 1e-4,
            "knob is 44 px above centre"
        );
        assert!(app.begin_selection_drag(knob_screen), "knob drag starts");
        assert_eq!(app.sel_drag.as_ref().unwrap().kind, SelDragKind::Rotate);
        let start_world = app.screen_to_world(rect, knob_screen);
        let target_world = rotate_world(start_world, pivot, 40.0);
        app.update_selection_drag(app.world_to_screen(rect, target_world));
        app.finish_selection_drag();
        assert_eq!(
            app.history.len(),
            history_before + 1,
            "rotation is one undo step"
        );
        assert_eq!(app.history_index, history_before);
        assert!(
            app.status_message
                .contains("Rotated 2 selected items by 40.00 deg"),
            "{}",
            app.status_message
        );
        let rotated_start = app.pattern.pieces[0].outline.start;
        let rotated_end = app.pattern.pieces[0].outline.segments[0].geometry.to();
        let want_start = rotate_world(start, pivot, 40.0);
        let want_end = rotate_world(first_end, pivot, 40.0);
        assert!(
            (rotated_start.x - want_start.x).abs() < 1e-3
                && (rotated_start.y - want_start.y).abs() < 1e-3,
            "start rotated: {rotated_start:?} vs {want_start:?}"
        );
        assert!(
            (rotated_end.x - want_end.x).abs() < 1e-3 && (rotated_end.y - want_end.y).abs() < 1e-3,
            "end rotated: {rotated_end:?} vs {want_end:?}"
        );
        assert!(
            rotated_start.x != start.x || rotated_start.y != start.y,
            "geometry actually moved"
        );

        // Undo restores the geometry; redo re-applies it; undo again restores it.
        app.undo();
        assert_eq!(app.history_index, 0);
        assert_eq!(app.pattern, app.history[0], "undo restores the pattern");
        assert_eq!(app.pattern.pieces[0].outline.start, start);
        assert_eq!(
            app.pattern.pieces[0].outline.segments[0].geometry.to(),
            first_end
        );
        assert_eq!(app.selection.len(), 2, "selection survives undo");
        app.redo();
        assert_eq!(app.pattern.pieces[0].outline.start, rotated_start);
        app.undo();
        assert_eq!(app.pattern.pieces[0].outline.start, start);

        // Centre handle drag: +40 px right, -25 px up = (+80, +50) mm at zoom 0.5.
        let (centre_screen, _, _) = app.selection_handle_screen(rect).expect("centre handle");
        assert!(
            app.begin_selection_drag(centre_screen),
            "centre drag starts"
        );
        assert_eq!(app.sel_drag.as_ref().unwrap().kind, SelDragKind::Move);
        let target_screen = Pos2::new(centre_screen.x + 40.0, centre_screen.y - 25.0);
        app.update_selection_drag(target_screen);
        app.finish_selection_drag();
        assert_eq!(
            app.history.len(),
            history_before + 1,
            "move after undo is one new undo step"
        );
        assert_eq!(
            app.history_index, history_before,
            "move sits at the top of the history"
        );
        assert!(
            app.status_message
                .contains("Moved 2 selected items by (80.00, 50.00) mm"),
            "{}",
            app.status_message
        );
        let moved_start = app.pattern.pieces[0].outline.start;
        let moved_end = app.pattern.pieces[0].outline.segments[0].geometry.to();
        assert!(
            (moved_start.x - (start.x + 80.0)).abs() < 1e-3
                && (moved_start.y - (start.y + 50.0)).abs() < 1e-3,
            "start moved: {moved_start:?}"
        );
        assert!(
            (moved_end.x - (first_end.x + 80.0)).abs() < 1e-3
                && (moved_end.y - (first_end.y + 50.0)).abs() < 1e-3,
            "end moved: {moved_end:?}"
        );
        app.undo();
        assert_eq!(app.history_index, 0);
        assert_eq!(
            app.pattern.pieces[0].outline.start, start,
            "undo restores the moved point"
        );
        assert_eq!(app.pattern, app.history[0]);
    }

    #[test]
    fn desktop_selection_deletes_trim_buttonhole_point_and_piece_with_undo_and_reload() {
        let mut app = selection_test_app(TemplateKind::Ensemble);
        let pocket = [
            PVec2::new(970.8, -390.0),
            PVec2::new(1090.8, -390.0),
            PVec2::new(1090.8, -230.0),
            PVec2::new(970.8, -230.0),
        ];
        muslin_core::add_blank_piece(&mut app.pattern, "pocket", "Pocket", &pocket, 0).unwrap();
        app.history = vec![app.pattern.clone()];
        app.history_index = 0;
        let rect = app.canvas_rect;

        let trim_id = app.pattern.trims[0].id.clone();
        let hole_id = app.pattern.buttonholes[0].id.clone();
        let trim_c = crate::selection::trim_center(&app.pattern, &trim_id).expect("trim centre");
        let hole_c =
            crate::selection::buttonhole_center(&app.pattern, &hole_id).expect("hole centre");
        let pocket_piece = app
            .pattern
            .pieces
            .iter()
            .find(|p| p.id == "pocket")
            .unwrap()
            .clone();
        let pocket_end = pocket_piece
            .outline
            .segments
            .iter()
            .find(|s| s.id == "edge_1")
            .unwrap()
            .geometry
            .to();
        for world in [trim_c, hole_c, pocket_end] {
            let pos = app.world_to_screen(rect, world);
            app.toggle_selection_at(pos);
        }
        // Piece hit test: the centroid of the skirt piece, clear of points, trims and holes.
        let skirt = app
            .pattern
            .pieces
            .iter()
            .find(|p| p.id == "skirt_front")
            .unwrap()
            .clone();
        let skirt_centroid = polygon_centroid(&sample_path(&skirt.outline, 18));
        // Pick a point inside the skirt clear of the pleat, pin and tack markers.
        let skirt_c = [
            (45.0, -70.0),
            (-45.0, -70.0),
            (60.0, -110.0),
            (-60.0, -110.0),
            (20.0, -140.0),
        ]
        .iter()
        .map(|(dx, dy)| PVec2::new(skirt_centroid.x + dx, skirt_centroid.y + dy))
        .find(|p| {
            app.hit_selection_item(app.world_to_screen(rect, *p))
                == Some(SelectionItem::Piece {
                    piece: "skirt_front".to_owned(),
                })
        })
        .expect("a clear point inside the skirt piece");
        app.toggle_selection_at(app.world_to_screen(rect, skirt_c));
        let kinds: Vec<&str> = app
            .selection
            .iter()
            .map(|it| match it {
                SelectionItem::Point { .. } => "point",
                SelectionItem::Piece { .. } => "piece",
                SelectionItem::Dart { .. } => "dart",
                SelectionItem::Trim { .. } => "trim",
                SelectionItem::Buttonhole { .. } => "buttonhole",
                SelectionItem::Pin { .. } => "pin",
                SelectionItem::Tack { .. } => "tack",
                SelectionItem::Pleat { .. } => "pleat",
                SelectionItem::SeamAllowance { .. } => "seam allowance",
            })
            .collect();
        assert_eq!(app.selection.len(), 4, "four items selected: {kinds:?}");
        for want in ["point", "piece", "trim", "buttonhole"] {
            assert!(kinds.contains(&want), "selection has {want}: {kinds:?}");
        }
        assert_eq!(app.history.len(), 1, "selection is not an edit");
        let before = (
            app.pattern.trims.len(),
            app.pattern.buttonholes.len(),
            app.pattern.pieces.len(),
        );

        app.delete_selected();
        assert_eq!(app.history.len(), 2, "delete is one undo step");
        assert!(
            app.status_message
                .contains("Deleted 4 selected items in one edit"),
            "{}",
            app.status_message
        );
        assert_eq!(app.pattern.trims.len(), before.0 - 1);
        assert_eq!(app.pattern.buttonholes.len(), before.1 - 1);
        assert_eq!(app.pattern.pieces.len(), before.2 - 1);
        assert_eq!(
            app.pattern
                .pieces
                .iter()
                .find(|p| p.id == "pocket")
                .unwrap()
                .outline
                .segments
                .len(),
            3,
            "blank piece point removed"
        );
        assert!(app.selection.is_empty());
        app.undo();
        assert_eq!(app.history_index, 0);
        assert_eq!(app.pattern.trims.len(), before.0);
        assert_eq!(app.pattern.buttonholes.len(), before.1);
        assert_eq!(app.pattern.pieces.len(), before.2);
        assert_eq!(
            app.pattern
                .pieces
                .iter()
                .find(|p| p.id == "pocket")
                .unwrap()
                .outline
                .segments
                .len(),
            4,
            "undo restores the removed point"
        );
        assert_eq!(app.pattern, app.history[0]);

        // Deleting a point whose segment is used by a seam line is refused with no change.
        let seam_piece = app
            .pattern
            .pieces
            .iter()
            .find(|p| !p.seam_lines.is_empty())
            .cloned();
        if let Some(piece) = seam_piece {
            let seam_segment = piece.seam_lines[0].segment_ids[0].clone();
            let seg = piece
                .outline
                .segments
                .iter()
                .find(|s| s.id == seam_segment)
                .unwrap();
            app.toggle_selection_item(SelectionItem::Point {
                piece: piece.id.clone(),
                segment: Some(seam_segment),
                field: PointField::To,
            });
            let pattern_before = app.pattern.clone();
            let history_before = app.history.len();
            app.delete_selected();
            assert_eq!(
                app.pattern, pattern_before,
                "refused delete changes nothing"
            );
            assert_eq!(
                app.history.len(),
                history_before,
                "refused delete is not an undo step"
            );
            assert!(
                app.status_message.contains("Delete rejected"),
                "{}",
                app.status_message
            );
            app.selection.clear();
            let _ = seg;
        }

        // Reload survival: save, load the .muslin file, move one point, undo restores the loaded value.
        let path = std::env::temp_dir().join(format!(
            "muslin-desktop-selection-{}.muslin",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        app.pattern.save(&path).unwrap();
        let loaded = Pattern::load(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let mut reloaded = selection_test_app(TemplateKind::Ensemble);
        reloaded.replace_pattern(loaded.clone(), false);
        assert_eq!(reloaded.history.len(), 1);
        assert_eq!(reloaded.history_index, 0);
        let rect = reloaded.canvas_rect;
        let point = reloaded.pattern.pieces[0].outline.segments[0].geometry.to();
        let pos = reloaded.world_to_screen(rect, point);
        reloaded.toggle_selection_at(pos);
        assert_eq!(reloaded.selection.len(), 1, "point selected after reload");
        assert_eq!(
            reloaded.selection[0],
            SelectionItem::Point {
                piece: reloaded.pattern.pieces[0].id.clone(),
                segment: Some(reloaded.pattern.pieces[0].outline.segments[0].id.clone()),
                field: PointField::To,
            }
        );
        let (centre_screen, _, _) = reloaded
            .selection_handle_screen(rect)
            .expect("centre after reload");
        assert!(reloaded.begin_selection_drag(centre_screen));
        reloaded.update_selection_drag(Pos2::new(centre_screen.x + 30.0, centre_screen.y));
        reloaded.finish_selection_drag();
        assert_eq!(reloaded.history.len(), 2, "reloaded move is one undo step");
        let moved = reloaded.pattern.pieces[0].outline.segments[0].geometry.to();
        assert!(
            (moved.x - (point.x + 60.0)).abs() < 1e-6 && (moved.y - point.y).abs() < 1e-6,
            "moved by 60 mm at zoom 0.5: {moved:?}"
        );
        reloaded.undo();
        assert_eq!(reloaded.history_index, 0);
        assert_eq!(reloaded.pattern, loaded, "undo restores the loaded pattern");
        assert_eq!(
            reloaded.pattern.pieces[0].outline.segments[0].geometry.to(),
            point
        );
        assert_eq!(
            reloaded.selection.len(),
            1,
            "selection survives undo after reload"
        );
    }

    #[test]
    fn desktop_3d_drag_moves_selected_piece_and_undo_restores_particles_exactly() {
        let mut app = selection_test_app(TemplateKind::Panel);
        let config = SimConfig {
            avatar: false,
            steps: 6,
            spacing_mm: 45.0,
            substeps: 1,
            iterations: 4,
            ..SimConfig::default()
        };
        let baseline = muslin_core::simulate(&app.pattern, &config).expect("baseline simulate");
        let piece_id = baseline.pieces[0].id.clone();
        let piece_index = app
            .pattern
            .pieces
            .iter()
            .position(|p| p.id == piece_id)
            .expect("piece id from result pieces exists in pattern");
        let old_start = app.pattern.pieces[piece_index].outline.segments[0]
            .geometry
            .to();
        app.selected_piece = Some(piece_index);
        app.result = Some(baseline.clone());
        app.frames.clear();
        app.current_frame = 0;
        app.mode = ViewMode::View3d;
        app.camera = Camera::default();
        let rect = Rect::from_min_size(Pos2::new(20.0, 30.0), Vec2::new(900.0, 620.0));
        app.canvas_rect = rect;
        let history_before = app.history.len();
        let _ = &mut app;

        let handle = app
            .drag3d_handle_screen(rect)
            .expect("3D handle projects into the viewport");
        let anchor = app.piece_region_mean(&piece_id).expect("piece region mean");
        let basis = app.drag3d_basis(rect, anchor).expect("camera basis");
        // Screen delta for a +50 mm pattern X move = +0.05 m world X through the camera.
        let drag_to = Pos2::new(
            handle.x + (basis[0][0] * 0.05) as f32,
            handle.y + (basis[1][0] * 0.05) as f32,
        );
        assert!(
            app.begin_drag3d(rect, handle),
            "pointer on handle starts drag"
        );
        assert!(app.drag3d.is_some());
        app.update_drag3d(drag_to);
        app.finish_drag3d();
        assert!(app.drag3d.is_none(), "drag cleared on release");
        assert_eq!(app.history.len(), history_before + 1, "one undo step");
        assert!(
            app.status_message.contains("Moved piece") && app.status_message.contains("3D cloth"),
            "status: {}",
            app.status_message
        );
        let new_start = app.pattern.pieces[piece_index].outline.segments[0]
            .geometry
            .to();
        let move_tol_mm = 0.05;
        assert!(
            (new_start.x - old_start.x - 50.0).abs() < move_tol_mm
                && (new_start.y - old_start.y).abs() < move_tol_mm,
            "piece start moved by ({:.4}, {:.4}) mm, expected (+50, 0) within {} mm",
            new_start.x - old_start.x,
            new_start.y - old_start.y,
            move_tol_mm
        );

        let after_move = muslin_core::simulate(&app.pattern, &config).expect("simulate after move");
        let region_mean = |result: &muslin_core::SimulationResult| -> [f64; 3] {
            let region = result
                .pieces
                .iter()
                .find(|r| r.id == piece_id)
                .expect("piece region in result");
            let slice = &result.positions_m[region.particle_range[0]..region.particle_range[1]];
            let n = slice.len() as f64;
            let mut sum = [0.0_f64; 3];
            for p in slice {
                sum[0] += p.x;
                sum[1] += p.y;
                sum[2] += p.z;
            }
            [sum[0] / n, sum[1] / n, sum[2] / n]
        };
        let base_mean = region_mean(&baseline);
        let moved_mean = region_mean(&after_move);
        let moved_tolerance_m = 0.04;
        assert!(
            moved_mean[0] - base_mean[0] > moved_tolerance_m,
            "piece particle mean moved in X by {:.4} m, must exceed {} m",
            moved_mean[0] - base_mean[0],
            moved_tolerance_m
        );
        let particle_count_changed = after_move.positions_m.len() != baseline.positions_m.len();
        assert!(
            particle_count_changed || moved_mean != base_mean,
            "particle positions changed after the move"
        );

        app.result = Some(after_move);
        let moved_handle = app
            .drag3d_handle_screen(rect)
            .expect("moved handle projects");
        assert!(
            moved_handle.distance(handle) > 5.0,
            "handle follows the moved cloth: {:.2} px from {:.2?}",
            moved_handle.distance(handle),
            handle
        );

        app.undo();
        assert_eq!(
            app.pattern,
            selection_test_app(TemplateKind::Panel).pattern,
            "undo restores the pattern"
        );
        assert!(app.drag3d.is_none());
        let restored = muslin_core::simulate(&app.pattern, &config).expect("simulate after undo");
        assert_eq!(
            restored.positions_m, baseline.positions_m,
            "particles after undo match the baseline exactly (0.0 m tolerance)"
        );

        // Reload survival: a saved .muslin opens with a fresh history; a 3D drag on it undoes to the loaded pattern.
        let path = std::env::temp_dir().join(format!(
            "muslin-desktop-3d-drag-{}.muslin",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        app.pattern.save(&path).unwrap();
        let loaded = Pattern::load(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let mut reloaded = selection_test_app(TemplateKind::Panel);
        reloaded.replace_pattern(loaded.clone(), false);
        assert_eq!(reloaded.history.len(), 1, "reload starts a fresh history");
        let reloaded_base =
            muslin_core::simulate(&reloaded.pattern, &config).expect("reloaded simulate");
        reloaded.selected_piece = Some(piece_index);
        reloaded.result = Some(reloaded_base);
        reloaded.mode = ViewMode::View3d;
        reloaded.camera = Camera::default();
        reloaded.canvas_rect = rect;
        let r_handle = reloaded
            .drag3d_handle_screen(rect)
            .expect("handle after reload");
        let r_anchor = reloaded
            .piece_region_mean(&piece_id)
            .expect("mean after reload");
        let r_basis = reloaded
            .drag3d_basis(rect, r_anchor)
            .expect("basis after reload");
        let r_to = Pos2::new(
            r_handle.x + (r_basis[0][0] * 0.03) as f32,
            r_handle.y + (r_basis[1][0] * 0.03) as f32,
        );
        assert!(reloaded.begin_drag3d(rect, r_handle));
        reloaded.update_drag3d(r_to);
        reloaded.finish_drag3d();
        assert_eq!(
            reloaded.history.len(),
            2,
            "reloaded 3D drag is one undo step"
        );
        reloaded.undo();
        assert_eq!(
            reloaded.pattern, loaded,
            "undo restores the reloaded pattern"
        );
        let r_restored =
            muslin_core::simulate(&reloaded.pattern, &config).expect("reloaded undo simulate");
        assert_eq!(
            r_restored.positions_m, baseline.positions_m,
            "reloaded undo particles match the baseline exactly (0.0 m tolerance)"
        );
    }

    #[test]
    fn seam_allowance_edits_are_one_undo_step_each() {
        let mut app = selection_test_app(TemplateKind::Panel);
        let before = app.pattern.clone();
        let piece_id = app.pattern.pieces[0].id.clone();
        let seg = app.pattern.pieces[0].outline.segments[0].id.clone();
        assert!(set_piece_seam_allowance(&mut app.pattern, &piece_id, 12.5).is_ok());
        app.on_pattern_edited(&format!("Set seam allowance on '{piece_id}' to 12.5 mm"));
        assert_eq!(
            app.history.len(),
            2,
            "piece seam allowance is one undo step"
        );
        assert!(set_edge_seam_allowance(&mut app.pattern, &piece_id, &seg, 16.0).is_ok());
        app.on_pattern_edited(&format!(
            "Set edge allowance on '{piece_id}.{seg}' to 16.0 mm"
        ));
        assert_eq!(app.history.len(), 3, "edge seam allowance is one undo step");
        assert_eq!(app.pattern.seam_allowances.len(), 2);
        assert!(app.pattern.seam_allowances.iter().any(|r| {
            r.piece == piece_id && r.segment.is_none() && (r.allow_mm - 12.5).abs() < 1e-9
        }));
        assert!(app.pattern.seam_allowances.iter().any(|r| {
            r.piece == piece_id
                && r.segment.as_deref() == Some(seg.as_str())
                && (r.allow_mm - 16.0).abs() < 1e-9
        }));
        app.undo();
        assert_eq!(
            app.pattern.seam_allowances.len(),
            1,
            "undo removes the edge rule"
        );
        assert!(app.pattern.seam_allowances[0].segment.is_none());
        app.undo();
        assert_eq!(
            app.pattern, before,
            "two undos restore the pattern before both seam allowance edits"
        );
        app.redo();
        assert_eq!(
            app.pattern.seam_allowances.len(),
            1,
            "redo restores the piece rule"
        );
        app.redo();
        assert_eq!(
            app.pattern.seam_allowances.len(),
            2,
            "redo restores the edge rule"
        );
        let history_len = app.history.len();
        let rejected = set_edge_seam_allowance(&mut app.pattern, &piece_id, "no-such-edge", 10.0);
        assert!(rejected.is_err(), "an unknown edge rule is rejected");
        assert_eq!(
            app.history.len(),
            history_len,
            "a rejected seam allowance is not an undo step"
        );
    }

    #[test]
    fn drag3d_rotation_knob_turns_the_piece_in_one_edit_and_undo_restores_it() {
        let mut app = test_app();
        app.headless = true;
        app.pattern = create_pattern(TemplateKind::Panel, None);
        let mut config = app.sim_config_for(&app.pattern);
        config.steps = 3;
        config.spacing_mm = 60.0;
        config.substeps = 1;
        config.iterations = 2;
        let result = simulate_with_frames(&app.pattern, &config, 1, |_| {}).unwrap();
        app.result = Some(result);
        app.selected_piece = Some(0);
        app.history = vec![app.pattern.clone()];
        app.history_index = 0;
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let ring = app
            .drag3d_handle_screen(rect)
            .expect("3D move ring on screen");
        let knob = app
            .drag3d_rotation_knob_screen(rect)
            .expect("3D rotation knob on screen");
        assert!((knob.x - ring.x).abs() < 1e-6);
        assert!((ring.y - knob.y - DRAG3D_ROT_OFFSET_PX).abs() < 1e-6);
        let piece = app.pattern.pieces[0].id.clone();
        let before = app.pattern.clone();
        let start_before = before.pieces[0].outline.start;
        let pivot = crate::selection::selection_centre(
            &before,
            &[SelectionItem::Piece {
                piece: piece.clone(),
            }],
        )
        .expect("piece pivot");
        let anchor = app.piece_region_mean(&piece).expect("cloth mean");
        let basis = app.drag3d_basis(rect, anchor).expect("basis");
        let v0 = MuslinApp::drag3d_translation_mm(
            basis,
            (knob.x - ring.x) as f64,
            (knob.y - ring.y) as f64,
        )
        .expect("start pattern vector");
        let a = 40.0_f64.to_radians();
        let v1 = PVec2::new(
            v0.x * a.cos() - v0.y * a.sin(),
            v0.x * a.sin() + v0.y * a.cos(),
        );
        let dwx = v1.x / 1000.0;
        let dwz = -v1.y / 1000.0;
        let sdx = basis[0][0] * dwx + basis[0][1] * dwz;
        let sdy = basis[1][0] * dwx + basis[1][1] * dwz;
        assert!(app.begin_drag3d(rect, knob), "knob hit");
        assert_eq!(
            app.drag3d.as_ref().map(|d| d.kind),
            Some(Drag3dKind::Rotate)
        );
        app.update_drag3d(Pos2::new(ring.x + sdx as f32, ring.y + sdy as f32));
        let after = app.pattern.pieces[0].outline.start;
        let r0 = start_before - pivot;
        let r1 = after - pivot;
        let measured = (r1.y.atan2(r1.x) - r0.y.atan2(r0.x)).to_degrees();
        assert!(
            (measured - 40.0).abs() < 0.01,
            "piece turned {measured} deg, asked 40"
        );
        let radius0 = (r0.x * r0.x + r0.y * r0.y).sqrt();
        let radius1 = (r1.x * r1.x + r1.y * r1.y).sqrt();
        assert!((radius0 - radius1).abs() < 1e-6, "pivot kept");
        assert!(app.sim_stale, "the stale result is flagged during the drag");
        assert_eq!(app.history.len(), 1, "drag frames add no history");
        app.finish_drag3d();
        assert!(
            app.status_message.contains("Rotated piece")
                && app.status_message.contains("in one edit"),
            "{}",
            app.status_message
        );
        assert_eq!(app.history.len(), 2, "release adds one undo step");
        app.undo();
        assert_eq!(app.history_index, 0);
        assert_eq!(app.pattern, before, "undo restores the pattern exactly");
        assert!(app.sim_stale, "undo also flags the stale result");
    }

    #[test]
    fn mirror_duplicate_and_grade_set_are_one_undo_step_each() {
        let mut app = test_app();
        app.headless = true;
        app.pattern = create_pattern(TemplateKind::Panel, None);
        app.history = vec![app.pattern.clone()];
        app.history_index = 0;
        app.selected_piece = Some(0);
        let before = app.pattern.clone();
        let piece = app.pattern.pieces[0].id.clone();
        let centre0 = crate::selection::selection_centre(
            &app.pattern,
            &[SelectionItem::Piece {
                piece: piece.clone(),
            }],
        )
        .unwrap();
        let start0 = app.pattern.pieces[0].outline.start;
        app.mirror_selected_piece();
        assert!(
            app.status_message.contains("Mirrored piece"),
            "{}",
            app.status_message
        );
        assert_eq!(app.history.len(), 2);
        assert_eq!(app.history_index, 1);
        let start1 = app.pattern.pieces[0].outline.start;
        let centre1 = crate::selection::selection_centre(
            &app.pattern,
            &[SelectionItem::Piece {
                piece: piece.clone(),
            }],
        )
        .unwrap();
        assert!((centre1.x - centre0.x).abs() < 1e-6 && (centre1.y - centre0.y).abs() < 1e-6);
        assert!((start1.x + start0.x - 2.0 * centre0.x).abs() < 1e-6);
        assert!((start1.y - start0.y).abs() < 1e-6);
        assert!(app.pattern.validate().is_ok());
        app.undo();
        assert_eq!(app.history_index, 0);
        assert_eq!(app.pattern, before);

        app.piece_duplicate_name = "Pocket copy".to_owned();
        app.duplicate_selected_piece();
        assert!(
            app.status_message.contains("Duplicated piece")
                && app.status_message.contains("in one edit"),
            "{}",
            app.status_message
        );
        assert_eq!(app.pattern.pieces.len(), 2);
        assert_eq!(app.pattern.pieces[1].name, "Pocket copy");
        assert_eq!(app.history.len(), 2);
        assert_eq!(app.history_index, 1);
        app.undo();
        assert_eq!(app.pattern, before);

        app.selected_piece = Some(0);
        let message = app.apply_grade_set(GradeSize::M, 30.0).unwrap();
        assert!(
            message.contains("6 sizes") && message.contains("in one edit"),
            "{message}"
        );
        assert_eq!(app.pattern.pieces.len(), 6);
        assert!(app.pattern.pieces.iter().any(|p| p.id == "panel@xs"));
        assert!(app.pattern.validate().is_ok());
        assert_eq!(app.history.len(), 2, "grade set is one undo step");
        app.undo();
        assert_eq!(app.pattern, before);
    }

    #[test]
    fn export_mesh_state_draped_and_flat_differ_in_obj_and_gltf() {
        let mut app = test_app();
        app.pattern = create_pattern(TemplateKind::Panel, None);
        let mut config = app.sim_config_for(&app.pattern);
        config.steps = 3;
        config.spacing_mm = 60.0;
        config.substeps = 1;
        config.iterations = 2;
        app.result = Some(simulate_with_frames(&app.pattern, &config, 1, |_| {}).unwrap());
        let dir = std::env::temp_dir().join(format!("muslin-mesh-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        app.export_mesh_state = MeshState::Draped;
        let draped_msg = app
            .export_to(ExportFormat::Obj, &dir.join("draped.obj"))
            .unwrap();
        assert!(draped_msg.contains("draped mesh"), "{draped_msg}");
        app.export_to(ExportFormat::Gltf, &dir.join("draped.gltf"))
            .unwrap();
        app.export_mesh_state = MeshState::Flat;
        let flat_msg = app
            .export_to(ExportFormat::Obj, &dir.join("flat.obj"))
            .unwrap();
        assert!(flat_msg.contains("flat mesh"), "{flat_msg}");
        app.export_to(ExportFormat::Gltf, &dir.join("flat.gltf"))
            .unwrap();
        let zs = |text: &str| -> Vec<f64> {
            text.lines()
                .filter(|l| l.starts_with("v "))
                .map(|l| l.split_whitespace().nth(3).unwrap().parse::<f64>().unwrap())
                .collect()
        };
        let draped = std::fs::read_to_string(dir.join("draped.obj")).unwrap();
        let flat = std::fs::read_to_string(dir.join("flat.obj")).unwrap();
        assert!(draped.contains("# mesh state: draped"));
        assert!(flat.contains("# mesh state: flat pattern"));
        assert!(!zs(&draped).is_empty());
        assert!(zs(&draped).iter().any(|z| z.abs() > 1e-4));
        assert!(zs(&flat).iter().all(|z| z.abs() < 1e-9));
        let draped_gltf = std::fs::read_to_string(dir.join("draped.gltf")).unwrap();
        let flat_gltf = std::fs::read_to_string(dir.join("flat.gltf")).unwrap();
        assert!(draped_gltf.contains("\"meshState\""));
        assert!(flat_gltf.contains("\"meshState\""));
        assert_ne!(draped_gltf, flat_gltf);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn quick_result(app: &mut MuslinApp, steps: usize, spacing_mm: f64) -> SimConfig {
        let mut config = app.sim_config_for(&app.pattern);
        config.avatar = false;
        config.self_collision = false;
        config.steps = steps;
        config.spacing_mm = spacing_mm;
        config.substeps = 1;
        config.iterations = 2;
        let baseline = muslin_core::simulate(&app.pattern, &config).expect("baseline simulate");
        app.result = Some(baseline);
        app.history = vec![app.pattern.clone()];
        app.history_index = 0;
        app.frames.clear();
        app.current_frame = 0;
        app.camera = Camera::default();
        app.mode = ViewMode::View3d;
        config
    }

    #[test]
    fn desktop_3d_point_and_trim_handles_move_single_items_with_exact_undo() {
        // A selected outline point has its own 3D handle; dragging it moves only that point.
        let mut app = selection_test_app(TemplateKind::Panel);
        let config = quick_result(&mut app, 4, 60.0);
        let piece_id = app.pattern.pieces[0].id.clone();
        let point_item = SelectionItem::Point {
            piece: piece_id.clone(),
            segment: None,
            field: PointField::Start,
        };
        app.selection = vec![point_item.clone()];
        app.selected_piece = Some(0);
        let rect = Rect::from_min_size(Pos2::new(20.0, 30.0), Vec2::new(900.0, 620.0));
        app.canvas_rect = rect;
        let handles = app.drag3d_item_handles(rect);
        assert_eq!(handles.len(), 1, "one handle for the selected point");
        let (screen, _, _, world, _) = handles[0].clone();
        let basis = app
            .drag3d_basis(rect, world)
            .expect("basis at the point handle");
        let before = app.pattern.clone();
        let old_start = app.pattern.pieces[0].outline.start;
        let drag_to = Pos2::new(
            screen.x + (basis[0][0] * 0.04) as f32,
            screen.y + (basis[1][0] * 0.04) as f32,
        );
        assert!(app.begin_drag3d(rect, screen), "point handle hit");
        assert_eq!(app.drag3d.as_ref().map(|d| d.kind), Some(Drag3dKind::Item));
        app.update_drag3d(drag_to);
        let moved = app.pattern.pieces[0].outline.start;
        assert!(
            (moved.x - old_start.x - 40.0).abs() < 0.1 && (moved.y - old_start.y).abs() < 0.1,
            "point moved by ({:.3}, {:.3}) mm, expected (+40, 0)",
            moved.x - old_start.x,
            moved.y - old_start.y
        );
        assert!(app.sim_stale, "drag flags the stale result");
        assert_eq!(app.history.len(), 1, "drag frames add no history");
        app.finish_drag3d();
        assert!(
            app.status_message.contains("Moved point")
                && app.status_message.contains("3D cloth")
                && app.status_message.contains("in one edit"),
            "{}",
            app.status_message
        );
        assert_eq!(app.history.len(), 2, "release adds one undo step");
        app.undo();
        assert_eq!(app.history_index, 0);
        assert_eq!(app.pattern, before, "undo restores the pattern exactly");
        let restored = muslin_core::simulate(&app.pattern, &config).expect("simulate after undo");
        assert_eq!(
            restored.positions_m,
            app.result.as_ref().unwrap().positions_m,
            "undo restores the baseline particles bit-identically"
        );

        // A selected trim has its own 3D handle; dragging it changes only the trim.
        let mut app = selection_test_app(TemplateKind::Ensemble);
        quick_result(&mut app, 3, 80.0);
        let trim_id = app.pattern.trims[0].id.clone();
        let trim_piece = app.pattern.trims[0].piece.clone();
        let piece_index = app
            .pattern
            .pieces
            .iter()
            .position(|p| p.id == trim_piece)
            .unwrap();
        app.selected_piece = Some(piece_index);
        app.selection = vec![SelectionItem::Trim {
            trim: trim_id.clone(),
        }];
        let handles = app.drag3d_item_handles(rect);
        assert_eq!(handles.len(), 1, "one handle for the selected trim");
        let (screen, _, _, world, _) = handles[0].clone();
        let basis = app
            .drag3d_basis(rect, world)
            .expect("basis at the trim handle");
        let before = app.pattern.clone();
        let trim_before = app
            .pattern
            .trims
            .iter()
            .find(|t| t.id == trim_id)
            .unwrap()
            .clone();
        let drag_to = Pos2::new(
            screen.x + (basis[0][0] * 0.03) as f32,
            screen.y + (basis[1][0] * 0.03) as f32,
        );
        assert!(app.begin_drag3d(rect, screen), "trim handle hit");
        app.update_drag3d(drag_to);
        let trim_after = app
            .pattern
            .trims
            .iter()
            .find(|t| t.id == trim_id)
            .unwrap()
            .clone();
        assert!(
            (trim_after.start_mm - trim_before.start_mm).abs() > 0.1
                || (trim_after.offset_mm - trim_before.offset_mm).abs() > 0.1,
            "trim moved: start {:.2} -> {:.2}, offset {:.2} -> {:.2}",
            trim_before.start_mm,
            trim_after.start_mm,
            trim_before.offset_mm,
            trim_after.offset_mm
        );
        assert_eq!(app.history.len(), 1, "drag frames add no history");
        app.finish_drag3d();
        assert!(
            app.status_message.contains("Moved trim") && app.status_message.contains("in one edit"),
            "{}",
            app.status_message
        );
        assert_eq!(app.history.len(), 2, "trim drag is one undo step");
        app.undo();
        assert_eq!(app.pattern, before, "undo restores the trim exactly");
        app.redo();
        assert_eq!(
            app.pattern
                .trims
                .iter()
                .find(|t| t.id == trim_id)
                .unwrap()
                .start_mm,
            trim_after.start_mm
        );
    }

    #[test]
    fn desktop_shift_click_band_select_move_and_delete_cover_pins_tacks_pleats_and_seam_allowance()
    {
        let mut app = selection_test_app(TemplateKind::Ensemble);
        let piece_id = app.pattern.pieces[0].id.clone();
        set_piece_seam_allowance(&mut app.pattern, &piece_id, 10.0).unwrap();
        if app.pattern.pins.is_empty() {
            let centroid = polygon_centroid(&sample_path(&app.pattern.pieces[0].outline, 8));
            muslin_core::add_pin(
                &mut app.pattern,
                muslin_core::PinGroup {
                    id: "sel-band-pin".to_owned(),
                    piece: piece_id.clone(),
                    target: PinTarget::Point {
                        at: PVec2::new(centroid.x + 7.0, centroid.y - 11.0),
                    },
                    release_step: None,
                },
            )
            .unwrap();
        }
        let pin_id = app.pattern.pins[0].id.clone();
        let tack_id = app.pattern.tacks[0].id.clone();
        let pleat_id = app.pattern.pleats[0].id.clone();
        app.history = vec![app.pattern.clone()];
        app.history_index = 0;
        let rect = app.canvas_rect;

        let pin_item = SelectionItem::Pin {
            pin: pin_id.clone(),
        };
        let tack_item = SelectionItem::Tack {
            tack: tack_id.clone(),
        };
        let pleat_item = SelectionItem::Pleat {
            pleat: pleat_id.clone(),
        };
        let allowance_item = SelectionItem::SeamAllowance {
            piece: piece_id.clone(),
        };
        let pin_anchor = crate::selection::pin_anchor(
            &app.pattern,
            app.pattern.pins.iter().find(|p| p.id == pin_id).unwrap(),
        )
        .unwrap();
        let tack_at = app
            .pattern
            .tacks
            .iter()
            .find(|t| t.id == tack_id)
            .unwrap()
            .at_a;
        let pleat_mid = crate::selection::pleat_center(&app.pattern, &pleat_id).unwrap();
        let allowance_at =
            crate::selection::seam_allowance_anchor(&app.pattern, &piece_id).unwrap();

        // Shift+click each anchor selects that item; selection is not an edit.
        for world in [pin_anchor, tack_at, pleat_mid, allowance_at] {
            app.toggle_selection_at(app.world_to_screen(rect, world));
        }
        assert_eq!(app.selection.len(), 4, "selection: {:?}", app.selection);
        for want in [&pin_item, &tack_item, &pleat_item, &allowance_item] {
            assert!(
                app.selection.contains(want),
                "selection contains {want:?}: {:?}",
                app.selection
            );
        }
        assert_eq!(app.history.len(), 1, "selection is not an edit");

        // Group move through the centre handle: +30 px right = +60 mm at zoom 0.5.
        let (centre_screen, _, _) = app.selection_handle_screen(rect).expect("selection centre");
        assert!(
            app.begin_selection_drag(centre_screen),
            "centre drag starts"
        );
        app.update_selection_drag(Pos2::new(centre_screen.x + 30.0, centre_screen.y));
        app.finish_selection_drag();
        assert_eq!(app.history.len(), 2, "group move is one undo step");
        assert!(
            app.status_message.contains("Moved 4 selected items"),
            "{}",
            app.status_message
        );
        let pin_moved = crate::selection::pin_anchor(
            &app.pattern,
            app.pattern.pins.iter().find(|p| p.id == pin_id).unwrap(),
        )
        .unwrap();
        assert!(
            (pin_moved.x - pin_anchor.x - 60.0).abs() < 1e-6
                && (pin_moved.y - pin_anchor.y).abs() < 1e-6,
            "pin moved by ({:.2}, {:.2}) mm",
            pin_moved.x - pin_anchor.x,
            pin_moved.y - pin_anchor.y
        );
        let tack_moved = app
            .pattern
            .tacks
            .iter()
            .find(|t| t.id == tack_id)
            .unwrap()
            .at_a;
        assert!((tack_moved.x - tack_at.x - 60.0).abs() < 1e-6);
        let pleat_moved = crate::selection::pleat_center(&app.pattern, &pleat_id).unwrap();
        assert!((pleat_moved.x - pleat_mid.x - 60.0).abs() < 1e-6);
        app.undo();
        assert_eq!(app.history_index, 0);
        assert_eq!(app.pattern, app.history[0], "undo restores all four items");

        // Group delete removes the pin, tack, pleat and the piece's seam-allowance rules.
        app.selection = vec![
            pin_item.clone(),
            tack_item.clone(),
            pleat_item.clone(),
            allowance_item.clone(),
        ];
        let counts = (
            app.pattern.pins.len(),
            app.pattern.tacks.len(),
            app.pattern.pleats.len(),
            app.pattern.seam_allowances.len(),
        );
        app.delete_selected();
        assert_eq!(app.history.len(), 2, "group delete is one undo step");
        assert!(
            app.status_message
                .contains("Deleted 4 selected items in one edit"),
            "{}",
            app.status_message
        );
        assert_eq!(app.pattern.pins.len(), counts.0 - 1);
        assert_eq!(app.pattern.tacks.len(), counts.1 - 1);
        assert_eq!(app.pattern.pleats.len(), counts.2 - 1);
        assert!(app.pattern.seam_allowances.is_empty());
        assert!(app.selection.is_empty());
        app.undo();
        assert_eq!(app.pattern, app.history[0], "undo restores deleted items");

        // Rubber-band drag-select over the pin and tack anchors selects both, and no edit.
        let pin_screen = app.world_to_screen(rect, pin_anchor);
        let tack_screen = app.world_to_screen(rect, tack_at);
        let start = Pos2::new(
            pin_screen.x.min(tack_screen.x) - 8.0,
            pin_screen.y.min(tack_screen.y) - 8.0,
        );
        let end = Pos2::new(
            pin_screen.x.max(tack_screen.x) + 8.0,
            pin_screen.y.max(tack_screen.y) + 8.0,
        );
        app.band_select = Some((start, end));
        app.band_additive = false;
        let before_band = app.pattern.clone();
        let history_before = app.history.len();
        app.finish_band_select(start, end);
        assert!(
            app.selection.contains(&pin_item) && app.selection.contains(&tack_item),
            "band selected: {:?}",
            app.selection
        );
        assert_eq!(
            app.history.len(),
            history_before,
            "band select is not an edit"
        );
        assert_eq!(app.pattern, before_band);
    }

    #[test]
    fn tack_edit_form_keeps_line_target_as_line_and_accepts_edge_and_seam_targets() {
        let mut app = selection_test_app(TemplateKind::Ensemble);
        let tack_id = app.pattern.tacks[0].id.clone();
        let target_piece = match &app.pattern.tacks[0].target {
            TackTarget::Point { piece, .. } | TackTarget::Line { piece, .. } => piece.clone(),
            TackTarget::Edge { piece, .. } => piece.clone(),
        };

        // Edit the existing line-target tack as a line: it stays a line with the new endpoints.
        app.open_edit_tack_modal(&tack_id);
        assert!(matches!(app.modal, Some(ModalKind::AddTack)));
        assert_eq!(app.tack_form.editing.as_deref(), Some(tack_id.as_str()));
        app.tack_form.kind = TackTargetKind::Line;
        app.tack_form.lx1 = "10".to_owned();
        app.tack_form.ly1 = "20".to_owned();
        app.tack_form.lx2 = "110".to_owned();
        app.tack_form.ly2 = "20".to_owned();
        app.add_tack_from_form();
        assert!(app.modal.is_none(), "the modal closes on save");
        let tack = app.pattern.tacks.iter().find(|t| t.id == tack_id).unwrap();
        assert!(
            matches!(&tack.target, TackTarget::Line { start, end, .. }
                if (start.x - 10.0).abs() < 1e-9
                    && (start.y - 20.0).abs() < 1e-9
                    && (end.x - 110.0).abs() < 1e-9),
            "line kept as a line: {:?}",
            tack.target
        );
        assert!(
            app.status_message.contains("Updated tack"),
            "{}",
            app.status_message
        );
        assert!(app.pattern.validate().is_ok());

        // Convert to a whole outline edge target.
        let segment = app
            .pattern
            .pieces
            .iter()
            .find(|p| p.id == target_piece)
            .unwrap()
            .outline
            .segments[0]
            .id
            .clone();
        app.open_edit_tack_modal(&tack_id);
        app.tack_form.kind = TackTargetKind::EdgeSegment;
        app.tack_form.target_piece = target_piece.clone();
        app.tack_form.edge_segment = segment.clone();
        app.add_tack_from_form();
        let tack = app.pattern.tacks.iter().find(|t| t.id == tack_id).unwrap();
        assert!(
            matches!(&tack.target, TackTarget::Edge { piece, segment: Some(seg), seam: None }
                if piece == &target_piece && seg == &segment),
            "edge segment target: {:?}",
            tack.target
        );
        assert!(app.pattern.validate().is_ok());
        let (edge_a, edge_b) =
            muslin_core::tack_target_polyline(&app.pattern, &tack.target).expect("edge polyline");
        assert!(edge_a.distance(edge_b) > 1.0, "edge target is a real line");
        let json = app.pattern.to_json().unwrap();
        assert!(json.contains("\"kind\":\"edge\"") || json.contains("\"kind\": \"edge\""));
        let restored = Pattern::from_json(&json).unwrap();
        assert_eq!(restored.tacks, app.pattern.tacks);

        // Convert to a whole seam line target.
        let seam_piece = app
            .pattern
            .pieces
            .iter()
            .find(|p| !p.seam_lines.is_empty())
            .map(|p| (p.id.clone(), p.seam_lines[0].id.clone()))
            .expect("a piece with a seam line");
        app.open_edit_tack_modal(&tack_id);
        app.tack_form.kind = TackTargetKind::EdgeSeam;
        app.tack_form.target_piece = seam_piece.0.clone();
        app.tack_form.edge_seam = seam_piece.1.clone();
        app.add_tack_from_form();
        let tack = app.pattern.tacks.iter().find(|t| t.id == tack_id).unwrap();
        assert!(
            matches!(&tack.target, TackTarget::Edge { piece, segment: None, seam: Some(seam) }
                if piece == &seam_piece.0 && seam == &seam_piece.1),
            "seam target: {:?}",
            tack.target
        );
        assert!(app.pattern.validate().is_ok());
        assert!(muslin_core::tack_target_polyline(&app.pattern, &tack.target).is_some());

        // The Add tack form also adds a new line-target tack directly.
        app.tack_form = TackForm {
            editing: None,
            id: "tack-line-new".to_owned(),
            piece: app.pattern.pieces[0].id.clone(),
            ax: "10".to_owned(),
            ay: "15".to_owned(),
            target_piece: target_piece.clone(),
            kind: TackTargetKind::Line,
            tx: String::new(),
            ty: String::new(),
            lx1: "0".to_owned(),
            ly1: "0".to_owned(),
            lx2: "90".to_owned(),
            ly2: "0".to_owned(),
            edge_segment: String::new(),
            edge_seam: String::new(),
        };
        app.add_tack_from_form();
        let added = app
            .pattern
            .tacks
            .iter()
            .find(|t| t.id == "tack-line-new")
            .expect("new line tack");
        assert!(matches!(added.target, TackTarget::Line { .. }));
        assert!(app.pattern.validate().is_ok());
    }

    #[test]
    fn export_manual_uv_with_decimation_keeps_uvs_and_reports_distortion() {
        let mut app = test_app();
        app.headless = true;
        app.pattern = create_pattern(TemplateKind::Panel, None);
        let mut config = app.sim_config_for(&app.pattern);
        config.steps = 3;
        config.spacing_mm = 45.0;
        config.substeps = 1;
        config.iterations = 2;
        let result = muslin_core::simulate(&app.pattern, &config).unwrap();
        let mut doc = UvEditDocument::new("panel", &result);
        let (layout, _) = doc.apply(&result).unwrap();
        let islands = layout.islands.len();
        assert!(doc.move_island(0, 0.03, -0.02, islands).unwrap());
        app.pattern.uv_edit = Some(doc);
        let source_triangles = result.triangles.len();
        app.result = Some(result);
        let dir =
            std::env::temp_dir().join(format!("muslin-density-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = (source_triangles / 2).max(8);
        app.export_decimate_triangles = target.to_string();
        let message = app
            .export_to(ExportFormat::Obj, &dir.join("dense.obj"))
            .expect("manual UV with decimation exports");
        assert!(message.contains("mesh density:"), "{message}");
        assert!(message.contains("UV stretch"), "{message}");
        assert!(!message.contains("NaN"), "{message}");
        let report = app.export_process_report.clone().expect("report stored");
        assert!(report.contains("triangles"), "{report}");
        let obj = std::fs::read_to_string(dir.join("dense.obj")).unwrap();
        assert!(obj.contains("# uv source: manual UV edit (Pattern::uv_edit)"));
        let faces = obj.lines().filter(|l| l.starts_with("f ")).count();
        assert!(
            faces < source_triangles,
            "decimated {faces} faces from {source_triangles}"
        );
        assert!(faces <= target + 8, "{faces} faces vs target {target}");
        assert!(obj.contains("vt "), "UVs written");

        // glTF also accepts the same density controls with the manual UV edit.
        let gltf_msg = app
            .export_to(ExportFormat::Gltf, &dir.join("dense.gltf"))
            .expect("manual UV with decimation exports to glTF");
        assert!(gltf_msg.contains("mesh density:"), "{gltf_msg}");
        let gltf = std::fs::read_to_string(dir.join("dense.gltf")).unwrap();
        assert!(gltf.contains("TEXCOORD_0"));
        assert!(gltf.contains("\"meshState\""));

        // Uniform remesh mode is accepted too, and a bad density value is refused cleanly.
        app.export_decimate_triangles = String::new();
        app.export_remesh_uniform = true;
        app.export_target_edge_mm = "30".to_owned();
        let remesh_msg = app
            .export_to(ExportFormat::Glb, &dir.join("remesh.glb"))
            .expect("manual UV with remesh exports");
        assert!(remesh_msg.contains("uniform_remesh"), "{remesh_msg}");
        app.export_decimate_triangles = "3".to_owned();
        let err = app
            .export_to(ExportFormat::Obj, &dir.join("bad.obj"))
            .unwrap_err();
        assert!(err.contains("Decimate triangle target"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn editor_exports_fbx_and_textured_obj_gltf_glb_with_fabric_paint() {
        let mut app = test_app();
        app.pattern = create_pattern(TemplateKind::Panel, None);
        let mut config = app.sim_config_for(&app.pattern);
        config.steps = 3;
        config.spacing_mm = 60.0;
        config.substeps = 1;
        config.iterations = 2;
        let result = simulate_with_frames(&app.pattern, &config, 1, |_| {}).unwrap();
        app.result = Some(result);
        let dir =
            std::env::temp_dir().join(format!("muslin-textured-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        app.export_fabric_pattern = FabricPattern::Checks;

        let fbx_msg = app
            .export_to(ExportFormat::Fbx, &dir.join("mesh.fbx"))
            .unwrap();
        assert!(fbx_msg.contains("ASCII FBX"), "{fbx_msg}");
        let fbx = std::fs::read_to_string(dir.join("mesh.fbx")).unwrap();
        assert!(fbx.contains("FBXHeaderExtension"), "FBX header written");
        assert!(fbx.contains("Geometry"), "FBX geometry written");

        let obj_msg = app
            .export_to(ExportFormat::TexturedObj, &dir.join("paint.obj"))
            .expect("textured OBJ export");
        assert!(obj_msg.contains("textured OBJ"), "{obj_msg}");
        let obj = std::fs::read_to_string(dir.join("paint.obj")).unwrap();
        let mtl = std::fs::read_to_string(dir.join("paint.mtl")).unwrap();
        let png = std::fs::read(dir.join("paint_texture.png")).expect("texture PNG written");
        assert!(obj.contains("mtllib"), "OBJ references the MTL");
        assert!(mtl.contains("map_Kd"), "MTL references the texture PNG");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "PNG signature");

        let gltf_msg = app
            .export_to(ExportFormat::TexturedGltf, &dir.join("paint.gltf"))
            .expect("textured glTF export");
        assert!(gltf_msg.contains("textured glTF"), "{gltf_msg}");
        let gltf = std::fs::read_to_string(dir.join("paint.gltf")).unwrap();
        assert!(
            gltf.contains("baseColorTexture"),
            "embedded texture referenced"
        );
        assert!(gltf.contains("\"mimeType\":\"image/png\"") || gltf.contains("image/png"));

        let glb_msg = app
            .export_to(ExportFormat::TexturedGlb, &dir.join("paint.glb"))
            .expect("textured GLB export");
        assert!(glb_msg.contains("textured GLB"), "{glb_msg}");
        let glb = std::fs::read(dir.join("paint.glb")).unwrap();
        assert_eq!(&glb[..4], b"glTF", "GLB magic");
        app.export_to(ExportFormat::Glb, &dir.join("plain.glb"))
            .unwrap();
        let plain_len = std::fs::metadata(dir.join("plain.glb")).unwrap().len();
        assert!(
            glb.len() as u64 > plain_len,
            "textured GLB {} bytes is larger than plain {plain_len}",
            glb.len()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn timeline_controls_use_the_shared_state_names_and_step_frames() {
        let mut app = test_app();
        let pattern = app.pattern.clone();
        let mut config = app.sim_config_for(&pattern);
        config.avatar = false;
        config.self_collision = false;
        config.steps = 6;
        config.spacing_mm = 60.0;
        config.substeps = 1;
        config.iterations = 2;
        let result = simulate_with_frames(&pattern, &config, 2, |_| {}).unwrap();
        assert!(result.frames.len() >= 3, "frames {}", result.frames.len());
        app.frames = result.frames.clone();
        app.current_frame = app.frames.len() - 1;
        app.result = Some(result);
        app.playing = false;
        app.viewport_dirty = false;
        // Previous frame clamps at 0 and stops playback.
        app.timeline_step(-1);
        assert_eq!(app.current_frame, app.frames.len() - 2);
        assert!(!app.playing);
        assert!(app.viewport_dirty);
        app.timeline_step(-100);
        assert_eq!(app.current_frame, 0);
        // Next frame clamps at the last frame.
        app.timeline_step(100);
        assert_eq!(app.current_frame, app.frames.len() - 1);
        // Play/pause toggles the desktop `playing` state; loop and speed cycle 0.5x/1x/2x.
        app.timeline_toggle_play();
        assert!(app.playing);
        app.timeline_toggle_play();
        assert!(!app.playing);
        let loop_before = app.loop_playback;
        app.timeline_toggle_loop();
        assert_eq!(app.loop_playback, !loop_before);
        app.playback_speed = 1.0;
        app.timeline_cycle_speed();
        assert_eq!(app.playback_speed, 2.0);
        app.timeline_cycle_speed();
        assert_eq!(app.playback_speed, 0.5);
        app.timeline_cycle_speed();
        assert_eq!(app.playback_speed, 1.0);
    }

    #[test]
    fn run_link_roundtrip_carries_body_and_avatar_and_restores_them() {
        let mut app = test_app();
        app.pattern = create_pattern(TemplateKind::Tshirt, None);
        app.settings.fabric = FabricKind::Denim;
        app.settings.steps = Some(60);
        app.settings.spacing_mm = Some(35.0);
        app.settings.substeps = Some(2);
        app.settings.iterations = Some(6);
        app.settings.wind_speed_m_s = 3.5;
        app.settings.self_collision = true;
        app.settings.body_size = BodySize::Large;
        app.settings.body_pose = BodyPose::TPose;
        app.settings.avatar_measurements = Some(AvatarMeasurements {
            height_cm: 191.0,
            chest_cm: 108.0,
            waist_cm: 91.0,
            hip_cm: 112.0,
        });
        app.settings.pose_blend = Some(PoseBlend {
            from: BodyPose::APose,
            to: BodyPose::TPose,
            t: 0.4,
        });
        app.settings.imported_avatar = Some(ImportedAvatar {
            name: "test-body".to_owned(),
            source_format: "obj".to_owned(),
            vertices_m: vec![
                muslin_core::Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
                muslin_core::Vec3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
                muslin_core::Vec3 {
                    x: 0.2,
                    y: 0.0,
                    z: 0.0,
                },
            ],
            triangles: vec![[0, 1, 2]],
            animation: None,
        });
        let link = app.encode_current_run_link().expect("encode run link");
        assert!(link.starts_with("#run=v3p."), "prefix: {}", &link[..20]);
        assert!(link.len() <= crate::run_link::RUN_LINK_V3_MAX);
        let mut other = test_app();
        other.pattern = create_pattern(TemplateKind::Panel, None);
        other.settings.body_size = BodySize::Small;
        other.settings.body_pose = BodyPose::Sitting;
        other.settings.imported_avatar = None;
        other.settings.avatar_measurements = None;
        other.settings.pose_blend = None;
        other.open_run_link(&link).expect("open run link");
        assert_eq!(other.pattern.pieces.len(), app.pattern.pieces.len());
        assert_eq!(other.settings.body_size, BodySize::Large);
        assert_eq!(other.settings.body_pose, BodyPose::TPose);
        assert_eq!(
            other.settings.avatar_measurements,
            Some(AvatarMeasurements {
                height_cm: 191.0,
                chest_cm: 108.0,
                waist_cm: 91.0,
                hip_cm: 112.0,
            })
        );
        assert_eq!(
            other.settings.pose_blend,
            Some(PoseBlend {
                from: BodyPose::APose,
                to: BodyPose::TPose,
                t: 0.4,
            })
        );
        let avatar = other
            .settings
            .imported_avatar
            .as_ref()
            .expect("imported avatar");
        assert_eq!(avatar.name, "test-body");
        assert_eq!(avatar.vertices_m.len(), 3);
        assert_eq!(avatar.triangles, vec![[0, 1, 2]]);
        assert_eq!(other.settings.fabric, FabricKind::Denim);
        assert_eq!(other.settings.steps, Some(60));
        assert_eq!(other.settings.spacing_mm, Some(35.0));
        assert_eq!(other.settings.substeps, Some(2));
        assert_eq!(other.settings.iterations, Some(6));
        assert_eq!(other.settings.wind_speed_m_s, 3.5);
        assert!(other.settings.self_collision);
        assert!(other.show_avatar);
        let config = other.sim_config_for(&other.pattern);
        assert_eq!(config.steps, 60);
        assert_eq!(config.spacing_mm, 35.0);
        assert_eq!(config.substeps, 2);
        assert_eq!(config.iterations, 6);
        assert_eq!(config.body_size, BodySize::Large);
        assert_eq!(config.body_pose, BodyPose::TPose);
        assert!(config.imported_avatar.is_some());
        assert_eq!(
            other.encode_current_run_link().unwrap(),
            link,
            "link is stable"
        );
    }

    #[test]
    fn old_run_link_without_body_or_avatar_opens_with_defaults_and_matches() {
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        let payload = serde_json::json!({
            "v": 3,
            "p": pattern,
            "r": {
                "steps": 40,
                "fabric": "cotton_poplin",
                "spacingMm": 45.0,
                "substeps": 1,
                "iterations": 4,
                "windSpeedMS": 0.0,
                "avatar": true,
                "selfCollision": false
            }
        });
        let text = serde_json::to_string(&payload).unwrap();
        let link = format!(
            "#run=v3p.{}",
            crate::run_link::b64url_encode(text.as_bytes())
        );
        let mut app = test_app();
        app.settings.body_size = BodySize::Large;
        app.settings.body_pose = BodyPose::Sitting;
        app.settings.avatar_measurements = Some(AvatarMeasurements {
            height_cm: 180.0,
            chest_cm: 100.0,
            waist_cm: 80.0,
            hip_cm: 100.0,
        });
        app.settings.pose_blend = Some(PoseBlend {
            from: BodyPose::APose,
            to: BodyPose::Sitting,
            t: 0.5,
        });
        app.settings.imported_avatar = Some(ImportedAvatar {
            name: "old".to_owned(),
            source_format: "obj".to_owned(),
            vertices_m: vec![muslin_core::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }],
            triangles: vec![],
            animation: None,
        });
        app.open_run_link(&link).expect("open old run link");
        assert_eq!(app.pattern.pieces.len(), 4);
        assert_eq!(app.settings.body_size, BodySize::Medium);
        assert_eq!(app.settings.body_pose, BodyPose::APose);
        assert_eq!(app.settings.avatar_measurements, None);
        assert_eq!(app.settings.pose_blend, None);
        assert_eq!(app.settings.imported_avatar, None);
        assert_eq!(app.settings.steps, Some(40));
        assert_eq!(app.settings.spacing_mm, Some(45.0));
        assert_eq!(app.settings.substeps, Some(1));
        assert_eq!(app.settings.iterations, Some(4));
        assert_eq!(app.settings.force_avatar, Some(true));
        let config = app.sim_config_for(&app.pattern);
        assert_eq!(config.body_size, BodySize::Medium);
        assert_eq!(config.body_pose, BodyPose::APose);
        assert!(config.avatar);
        assert!(config.imported_avatar.is_none());
        assert_eq!(config.avatar_measurements, None);
        assert_eq!(config.pose_blend, None);
        assert_eq!(config.steps, 40);
        assert_eq!(app.status_message, "Opened run link ({} characters): 4 pieces, body m a_pose pose, preset measurements, run 40 steps, cotton_poplin fabric, spacing 45 mm, 1 substeps, 4 iterations, wind 0 m/s, avatar on, self-collision off".replace("{}", &(link.len().to_string())));
    }

    #[test]
    fn malformed_run_link_is_rejected_and_leaves_the_app_unchanged() {
        let mut app = test_app();
        app.pattern = create_pattern(TemplateKind::Panel, None);
        app.settings.body_size = BodySize::Small;
        app.settings.body_pose = BodyPose::ArmsDown;
        let before = serde_json::to_string(&app.pattern).unwrap();
        for bad in [
            "",
            "https://example.invalid/no-fragment",
            "#run=v3p.",
            "#run=v3p.!!!not-base64!!!",
            "#run=v2p.e30",
        ] {
            let err = app.open_run_link(bad).expect_err("bad link must fail");
            assert!(!err.is_empty(), "clear error for {bad:?}");
            assert_eq!(serde_json::to_string(&app.pattern).unwrap(), before);
            assert_eq!(app.settings.body_size, BodySize::Small);
            assert_eq!(app.settings.body_pose, BodyPose::ArmsDown);
        }
        let mut app_large = test_app();
        app_large.settings.body_size = BodySize::Large;
        app_large.settings.body_pose = BodyPose::TPose;
        let err = app_large
            .open_run_link(&format!(
                "{}{}",
                "#run=v3p.",
                "A".repeat(crate::run_link::RUN_LINK_V3_MAX)
            ))
            .expect_err("over-cap link must fail");
        assert!(err.contains("above the"), "{err}");
        assert_eq!(app_large.settings.body_size, BodySize::Large);
        assert_eq!(app_large.settings.body_pose, BodyPose::TPose);
    }

    fn v30_fixture_app(app: &mut MuslinApp) {
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        app.pattern = pattern.clone();
        app.history = vec![pattern.clone()];
        app.history_index = 0;
        app.selected_piece = Some(0);
        let config = SimConfig {
            steps: 12,
            spacing_mm: 80.0,
            iterations: 3,
            rig_animation: true,
            avatar: true,
            ..SimConfig::default()
        };
        let result = muslin_core::simulate(&pattern, &config).expect("default T-shirt simulate");
        app.result = Some(result);
        app.camera = Camera::default();
        app.mode = ViewMode::View3d;
    }

    fn v30_fixture_path() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/rig/v30_fixture.rig.json")
    }

    #[test]
    fn v30_desktop_paint_brush_clip_authoring_and_rig_json_cross_open() {
        let mut app = test_app();
        app.headless = true;
        v30_fixture_app(&mut app);
        let fixture_path = v30_fixture_path();
        let fixture: RigData = serde_json::from_str(
            &std::fs::read_to_string(&fixture_path).expect("committed fixture rig"),
        )
        .expect("fixture is RigData JSON");
        let vertex_count = app.result.as_ref().unwrap().positions_m.len();
        fixture.validate(vertex_count).expect("fixture validates");

        // Open rig JSON (from the Rig panel path field) is what loads the fixture when the
        // drape has no rig yet: a rig JSON exported from the desktop or the browser.
        app.result.as_mut().unwrap().rig = None;
        app.rig_form.rig_json_path = fixture_path.display().to_string();
        app.open_rig_json_from_form();
        assert!(
            app.status_message.starts_with("Opened rig JSON"),
            "{}",
            app.status_message
        );
        assert_eq!(
            app.result.as_ref().unwrap().rig.as_ref(),
            Some(&fixture),
            "opened rig equals the committed fixture JSON"
        );

        // Skin weight brush on the 3D view: the pointer pick finds the cloth vertex under
        // the brush and paint_rig_dab paints through muslin_core::paint_skin_weights.
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0));
        let positions = app.result.as_ref().unwrap().positions_m.clone();
        let joint_index = fixture
            .joints
            .iter()
            .position(|joint| joint.name == "left_upper_arm")
            .expect("left_upper_arm joint");
        let rest = fixture.joints[joint_index].rest_position_m;
        let target = Vec3::new(rest[0], rest[1], rest[2]);
        let vertex = positions
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.distance(target).total_cmp(&b.distance(target)))
            .map(|(index, _)| index)
            .expect("cloth vertices");
        let point = positions[vertex];
        let local = app
            .project_local(rect, [point.x as f32, point.y as f32, point.z as f32])
            .expect("vertex projects into the 3D view");
        let screen = Pos2::new(rect.left() + local[0], rect.top() + local[1]);
        assert_eq!(
            app.nearest_cloth_vertex(rect, screen)
                .map(|(index, _)| index),
            Some(vertex),
            "screen pick returns the projected vertex"
        );
        app.rig_form.paint_joint = "left_upper_arm".to_owned();
        app.rig_form.paint_radius = 0.12;
        app.rig_form.paint_strength = 0.6;
        app.rig_form.paint_falloff = "smooth".to_owned();
        app.rig_form.paint_mode = true;
        app.rig_paint_before = app.result.as_ref().and_then(|result| result.rig.clone());
        assert!(app.paint_rig_dab(rect, screen), "dab hit the cloth");
        let painted = app.result.as_ref().unwrap().rig.clone().unwrap();
        assert_ne!(painted.vertex_weights, fixture.vertex_weights);
        painted.validate(vertex_count).expect("painted rig valid");
        assert!(
            app.rig_form
                .paint_status
                .starts_with("Painted joint 'left_upper_arm'"),
            "{}",
            app.rig_form.paint_status
        );
        assert!(app
            .rig_form
            .paint_status
            .contains(&format!("Brush centre vertex {vertex}.")));

        // Undo stroke restores the exact pre-stroke weights.
        app.undo_rig_paint_stroke();
        assert_eq!(app.result.as_ref().unwrap().rig.as_ref(), Some(&fixture));
        assert!(app
            .rig_form
            .paint_status
            .contains("Undo restored the skin weights of"));

        // Paint again, then Reset weights returns the generated skin.
        app.rig_paint_before = app.result.as_ref().and_then(|result| result.rig.clone());
        assert!(app.paint_rig_dab(rect, screen));
        app.reset_rig_weights();
        assert!(
            app.rig_form
                .paint_status
                .starts_with("Reset to generated weights"),
            "{}",
            app.rig_form.paint_status
        );
        let reset = app.result.as_ref().unwrap().rig.clone().unwrap();
        reset.validate(vertex_count).expect("reset rig valid");
        assert_eq!(reset.vertex_weights, fixture.vertex_weights);

        // Clip authoring through the Rig panel actions calls the same core functions as the
        // browser clip editor and produces the identical RigData.
        app.result.as_mut().unwrap().rig = Some(fixture.clone());
        let rotation_at = |angle: f64| {
            let half = angle * 0.5;
            [0.0, 0.0, half.sin(), half.cos()]
        };
        let mut form = app.rig_form.clone();
        form.new_clip_name = "authored".to_owned();
        {
            let result = app.result.as_mut().unwrap();
            let message = perform_rig_action(result, &form, RigAction::CreateClip).unwrap();
            assert!(message.contains("Created clip 'authored'"), "{message}");
            assert!(result
                .rig
                .as_ref()
                .unwrap()
                .clips
                .iter()
                .any(|clip| clip.name == "authored"));
        }
        form.clip_name = "authored".to_owned();
        form.key_joint = joint_index;
        for (time, angle) in [(0.0_f64, 0.0_f64), (0.5, 0.5), (0.25, 0.25)] {
            form.key_time = time;
            let rotation = rotation_at(angle);
            form.key_qx = rotation[0];
            form.key_qy = rotation[1];
            form.key_qz = rotation[2];
            form.key_qw = rotation[3];
            let message =
                perform_rig_action(app.result.as_mut().unwrap(), &form, RigAction::SetKey).unwrap();
            assert!(
                message.contains("Keyed joint 'left_upper_arm'"),
                "{message}"
            );
        }
        form.easing_time = 0.0;
        form.key_easing = "ease_in".to_owned();
        let message =
            perform_rig_action(app.result.as_mut().unwrap(), &form, RigAction::SetEasing).unwrap();
        assert!(message.contains("ease_in"), "{message}");
        form.easing_time = 0.25;
        form.key_easing = "step".to_owned();
        perform_rig_action(app.result.as_mut().unwrap(), &form, RigAction::SetEasing).unwrap();
        form.delete_key_time = 0.5;
        let message =
            perform_rig_action(app.result.as_mut().unwrap(), &form, RigAction::DeleteKey).unwrap();
        assert!(message.contains("Deleted key"), "{message}");
        let desktop_rig = app.result.as_ref().unwrap().rig.clone().unwrap();
        desktop_rig
            .validate(vertex_count)
            .expect("authored rig valid");

        // Expected: the same core calls made directly (the browser rig editor uses these).
        let mut expected = fixture.clone();
        create_clip(&mut expected, "authored", &[0.0, 0.5]).unwrap();
        for (time, angle) in [(0.0_f64, 0.0_f64), (0.5, 0.5), (0.25, 0.25)] {
            set_clip_key(
                &mut expected,
                "authored",
                "left_upper_arm",
                time,
                rotation_at(angle),
                None,
            )
            .unwrap();
        }
        set_clip_easing(&mut expected, "authored", 0.0, ClipEasing::EaseIn).unwrap();
        set_clip_easing(&mut expected, "authored", 0.25, ClipEasing::Step).unwrap();
        delete_clip_key(&mut expected, "authored", 0.5).unwrap();
        assert_eq!(
            desktop_rig, expected,
            "desktop clip authoring equals the core/browser rig calls"
        );

        // Export -> reload is what the other app reads: identical RigData, clip format kept.
        let json = serde_json::to_string_pretty(&desktop_rig).unwrap();
        let reloaded: RigData = serde_json::from_str(&json).unwrap();
        assert_eq!(reloaded, expected);
        let clip = reloaded
            .clips
            .iter()
            .find(|clip| clip.name == "authored")
            .unwrap();
        assert_eq!(clip.times_s, vec![0.0, 0.25]);
        assert_eq!(clip.easings[0], ClipEasing::EaseIn);
        assert_eq!(clip.easings[1], ClipEasing::Step);
        reloaded.validate(vertex_count).unwrap();

        // A rig JSON from a different drape is rejected and the current rig is kept.
        let bad =
            std::env::temp_dir().join(format!("muslin-v30-bad-rig-{}.json", std::process::id()));
        let mut truncated = expected.clone();
        truncated.vertex_weights.pop();
        truncated.vertex_joints.pop();
        std::fs::write(&bad, serde_json::to_string(&truncated).unwrap()).unwrap();
        app.rig_form.rig_json_path = bad.display().to_string();
        app.open_rig_json_from_form();
        assert!(
            app.status_message.contains("rejected"),
            "{}",
            app.status_message
        );
        assert_eq!(
            app.result.as_ref().unwrap().rig.as_ref(),
            Some(&expected),
            "rejected rig JSON leaves the current rig unchanged"
        );
        let _ = std::fs::remove_file(&bad);
    }

    #[test]
    fn editor_exports_binary_fbx_and_imports_the_rig_fixture_through_core() {
        assert_eq!(
            "fbx-binary".parse::<ExportFormat>().unwrap(),
            ExportFormat::FbxBinary
        );
        assert!(ExportFormat::FbxBinary.label().contains("Binary FBX 7.4"));
        let mut app = test_app();
        app.pattern = create_pattern(TemplateKind::Tshirt, None);
        let mut config = app.sim_config_for(&app.pattern);
        config.steps = 4;
        config.spacing_mm = 80.0;
        config.substeps = 1;
        config.iterations = 2;
        config.rig_animation = true;
        config.avatar = true;
        let result = simulate_with_frames(&app.pattern, &config, 1, |_| {}).unwrap();
        app.result = Some(result);
        let dir = std::env::temp_dir().join(format!("muslin-binfbx-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rig.fbx");
        let msg = app
            .export_to(ExportFormat::FbxBinary, &path)
            .expect("binary FBX export");
        assert!(msg.contains("binary FBX 7.4"), "{msg}");
        let bytes = std::fs::read(&path).unwrap();
        assert!(
            muslin_core::fbx_binary::is_fbx_binary(&bytes),
            "desktop export writes a binary FBX header"
        );
        // The same core importer the CLI uses reads the desktop export back with its rig.
        let imported = muslin_core::import_fbx_auto(&bytes).expect("import desktop export");
        assert_eq!(imported.format, "fbx_binary");
        let rig = imported.rig.expect("rig exported with the T-shirt result");
        assert!(rig.joints.len() >= 13, "{} joints", rig.joints.len());
        assert_eq!(
            rig.vertex_weights.len(),
            imported.document.positions_m.len()
        );
        let max_sum_err = rig
            .vertex_weights
            .iter()
            .map(|w| (w.iter().sum::<f32>() - 1.0).abs())
            .fold(0.0f32, f32::max);
        assert!(max_sum_err <= 1e-6, "weights sum error {max_sum_err}");
        // The committed 14-joint fixture opens through that same core entry point.
        let fixture = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/fbx/rigmesh_v31.fbx"
        ))
        .unwrap();
        let fixture_import = muslin_core::import_fbx_auto(&fixture).expect("import fixture");
        assert_eq!(fixture_import.rig.expect("fixture rig").joints.len(), 14);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
