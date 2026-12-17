//! The Muslin desktop editor: state, 2D pattern canvas, 3D viewport, timeline, and inspector.

use crate::icons::draw_icon;
use crate::theme::*;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Layout, PointerButton, Pos2,
    Rect, RichText, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
};
use muslin_core::export::write_obj;
use muslin_core::geom2d::{distance_point_to_segment, point_in_polygon, polygon_centroid};
use muslin_core::templates::{add_rectangular_panel, create_pattern};
use muslin_core::{
    add_internal_line, add_pleat, add_point, add_seam, add_sewing, add_tack, remove_pleat,
    remove_point, remove_seam, remove_tack, set_outline_point, set_piece_layer,
    simulate_with_frames, sketch_to_draft, AvatarSpec, BezierPath, BodyPose, BodySize, DesignDraft,
    FabricKind, InternalLineKind, PathSegment, Pattern, Pleat, PointField, SeamRef,
    SegmentGeometry, SewingRelation, SimConfig, SimulationFrame, SimulationResult, SketchOptions,
    Tack, TackTarget, TemplateKind, Vec2 as PVec2, Vec3,
};
use muslin_render::{Camera, ClothFrame, RenderSettings, ViewportRenderer};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

pub const TOP_BAR_HEIGHT: f32 = 52.0;
pub const BOTTOM_BAR_HEIGHT: f32 = 28.0;
pub const RAIL_WIDTH: f32 = 56.0;
pub const INSPECTOR_WIDTH: f32 = 300.0;
pub const TIMELINE_HEIGHT: f32 = 52.0;
pub const STUDIO_SPLIT: f32 = 0.44;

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
            Tool::Select => "Drag a point to move it. Drag a piece to select it.",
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Studio,
    View3d,
    View2d,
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
}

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
}

#[derive(Clone)]
struct TackForm {
    id: String,
    piece: String,
    ax: String,
    ay: String,
    target_piece: String,
    mode_line: bool,
    tx: String,
    ty: String,
    lx1: String,
    ly1: String,
    lx2: String,
    ly2: String,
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
    settings: AppSimSettings,
    tack_form: TackForm,
    pleat_form: PleatForm,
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
    viewport_renderer: Option<Result<ViewportRenderer, String>>,
    viewport_texture: Option<TextureHandle>,
    viewport_texture_size: [u32; 2],
    viewport_error: Option<String>,
    viewport_dirty: bool,
    viewport_adapter: String,
    drag_point: Option<VertexSel>,
    drag_before: Option<Pattern>,
    line_drag_start: Option<PVec2>,
    line_drag_preview: Option<PVec2>,
    modal: Option<ModalKind>,
    modal_path: String,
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
            id: String::new(),
            piece: String::new(),
            ax: String::new(),
            ay: String::new(),
            target_piece: String::new(),
            mode_line: false,
            tx: String::new(),
            ty: String::new(),
            lx1: String::new(),
            ly1: String::new(),
            lx2: String::new(),
            ly2: String::new(),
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
        };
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
            settings: AppSimSettings::default(),
            tack_form,
            pleat_form,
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
            viewport_renderer: None,
            viewport_texture: None,
            viewport_texture_size: [0, 0],
            viewport_error: None,
            viewport_dirty: true,
            viewport_adapter: String::new(),
            drag_point: None,
            drag_before: None,
            line_drag_start: None,
            line_drag_preview: None,
            modal: None,
            modal_path: String::new(),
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

    /// Pixel size of the 3D viewport for a window of `width` x `height` logical points.
    pub fn viewport_pixel_size(&self, width: u32, height: u32) -> Option<[u32; 2]> {
        let w = width as f32;
        let h = height as f32;
        let central_w = (w - RAIL_WIDTH - INSPECTOR_WIDTH).max(0.0);
        let view_h = (h - TOP_BAR_HEIGHT - BOTTOM_BAR_HEIGHT - TIMELINE_HEIGHT).max(0.0);
        match self.mode {
            ViewMode::Studio => {
                let w2d = (central_w * STUDIO_SPLIT).floor();
                let w3d = (central_w - w2d).floor();
                Some([w3d.max(1.0) as u32, view_h.max(1.0) as u32])
            }
            ViewMode::View3d => Some([central_w.max(1.0) as u32, view_h.max(1.0) as u32]),
            ViewMode::View2d => None,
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
        let mut config = self.sim_config_for(&self.pattern);
        if let Some(steps) = headless.steps {
            config.steps = steps.max(1);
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
            });
        }
        self.current_frame = match frame_select {
            FrameSelect::First => 0,
            FrameSelect::Mid => frames.len() / 2,
            FrameSelect::Last => frames.len() - 1,
        };
        self.frames = frames;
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

    fn render_viewport_rgba(
        &self,
        renderer: &ViewportRenderer,
        px: [u32; 2],
    ) -> Result<Vec<u8>, String> {
        let result = self.result.as_ref();
        let settings = RenderSettings {
            width: px[0],
            height: px[1],
            camera: self.camera,
            show_avatar: self.show_avatar,
            show_floor: self.show_floor,
            body_size: result.map(|r| r.config.body_size).unwrap_or_default(),
            body_pose: result.map(|r| r.config.body_pose).unwrap_or_default(),
        };
        let positions: Option<&[Vec3]> = if self.frames.is_empty() {
            result.map(|r| r.positions_m.as_slice())
        } else {
            let index = self.current_frame.min(self.frames.len() - 1);
            Some(self.frames[index].positions_m.as_slice())
        };
        match (result, positions) {
            (Some(result), Some(positions)) if positions.len() == result.positions_m.len() => {
                let frame = ClothFrame {
                    positions,
                    triangles: &result.triangles,
                    pieces: &result.pieces,
                };
                renderer.render_rgba(Some(&frame), &settings)
            }
            _ => renderer.render_rgba(None, &settings),
        }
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
        let avatar = Self::uses_avatar(pattern);
        let mut config = SimConfig {
            avatar,
            steps: if avatar { 240 } else { 180 },
            spacing_mm: 25.0,
            iterations: if avatar { 12 } else { 8 },
            body_size: self.settings.body_size,
            body_pose: self.settings.body_pose,
            self_collision: self.settings.self_collision,
            layer_gap_mm: self.settings.layer_gap_mm,
            ..SimConfig::default()
        };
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
                .size(10.0)
                .color(FAINT),
        );
        ui.add_space(4.0);
        ui.label(RichText::new("Prompt").size(10.5).color(MUTED));
        ui.add(
            egui::TextEdit::singleline(&mut self.design_prompt)
                .hint_text("pleated midi skirt in denim")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new("Sketch path (.svg / .png), optional")
                .size(10.5)
                .color(MUTED),
        );
        ui.add(
            egui::TextEdit::singleline(&mut self.design_sketch)
                .hint_text("examples/sketch-dress.png")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(4.0);
        if action_button(ui, "sparkles", "Generate draft", true, true).clicked() {
            self.generate_design_draft();
        }
        if let Some(err) = &self.design_error {
            ui.label(RichText::new(err).size(10.5).color(DANGER));
        }
        if let Some(draft) = self.design_draft.clone() {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                pill(ui, "DRAFT", WARNING);
                ui.label(
                    RichText::new("Not simulated until you accept")
                        .size(10.0)
                        .color(FAINT),
                );
            });
            ui.label(
                RichText::new(&draft.understanding.summary)
                    .size(11.5)
                    .color(TEXT),
            );
            ui.add_space(3.0);
            for field in draft.understanding.fields.iter().take(10) {
                ui.label(
                    RichText::new(format!(
                        "{}: {} ({})",
                        field.field, field.value, field.source
                    ))
                    .size(10.0)
                    .color(MUTED),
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
                .size(10.5)
                .color(TEXT),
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
                    .size(10.0)
                    .color(MUTED),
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
                    .size(10.0)
                    .color(DANGER),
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

    fn start_simulation(&mut self) {
        if let Some(cancel) = self.sim_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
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
                        });
                    } else if let Some(last) = self.frames.last_mut() {
                        if last.step != result.summary.step_count {
                            self.frames.push(SimulationFrame {
                                step: result.summary.step_count,
                                simulated_time_s: result.summary.simulated_time_s,
                                positions_m: result.positions_m.clone(),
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
                    self.result = Some(*result);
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
        if !self.playing || self.frames.len() < 2 {
            return;
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        self.play_accum += dt;
        let interval = 1.0 / 12.0;
        if self.play_accum >= interval {
            self.play_accum -= interval;
            self.current_frame = (self.current_frame + 1) % self.frames.len();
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
        self.status_message = message.to_owned();
        self.viewport_dirty = true;
    }

    fn undo(&mut self) {
        if self.history_index > 0 {
            self.history_index -= 1;
            self.pattern = self.history[self.history_index].clone();
            self.sim_stale = self.result.is_some();
            self.selected_vertex = None;
            self.selected_sewing = None;
            self.selected_piece = self
                .selected_piece
                .map(|i| i.min(self.pattern.pieces.len().saturating_sub(1)));
            self.status_message = "Undo".to_owned();
            self.viewport_dirty = true;
        }
    }

    fn redo(&mut self) {
        if self.history_index + 1 < self.history.len() {
            self.history_index += 1;
            self.pattern = self.history[self.history_index].clone();
            self.sim_stale = self.result.is_some();
            self.selected_vertex = None;
            self.selected_sewing = None;
            self.selected_piece = self
                .selected_piece
                .map(|i| i.min(self.pattern.pieces.len().saturating_sub(1)));
            self.status_message = "Redo".to_owned();
            self.viewport_dirty = true;
        }
    }

    fn replace_pattern(&mut self, pattern: Pattern, start_sim: bool) {
        self.pattern = pattern;
        self.history = vec![self.pattern.clone()];
        self.history_index = 0;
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
        if let Some(cancel) = self.sim_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.sim_rx = None;
        if start_sim {
            self.start_simulation();
        }
    }

    fn open_path(&mut self, path: &str) {
        let path_buf = PathBuf::from(path.trim());
        if path.trim().is_empty() {
            self.status_message = "Enter a pattern path to open.".to_owned();
            return;
        }
        match Pattern::load(&path_buf) {
            Ok(pattern) => {
                self.pattern_path = Some(path_buf.clone());
                self.replace_pattern(pattern, !self.headless);
                self.modal = None;
                self.status_message = format!("Opened {}", path_buf.display());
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
                self.modal = None;
                self.status_message = format!("Saved {}", path_buf.display());
            }
            Err(err) => {
                self.status_message = format!("Could not save pattern: {err}");
            }
        }
    }

    fn export_obj_path(&mut self, path: &str) {
        let Some(result) = &self.result else {
            self.status_message = "Run a simulation before exporting OBJ.".to_owned();
            return;
        };
        let path_buf = PathBuf::from(path.trim());
        if path.trim().is_empty() {
            self.status_message = "Enter an OBJ path.".to_owned();
            return;
        }
        match write_obj(result, &path_buf) {
            Ok(bytes) => {
                self.modal = None;
                self.status_message =
                    format!("Exported OBJ to {} ({bytes} bytes)", path_buf.display());
            }
            Err(err) => {
                self.status_message = format!("Could not export OBJ: {err}");
            }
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
            let target = if form.mode_line {
                TackTarget::Line {
                    piece: form.target_piece.trim().to_owned(),
                    start: PVec2::new(
                        Self::parse_mm(&form.lx1, "line start X")?,
                        Self::parse_mm(&form.ly1, "line start Y")?,
                    ),
                    end: PVec2::new(
                        Self::parse_mm(&form.lx2, "line end X")?,
                        Self::parse_mm(&form.ly2, "line end Y")?,
                    ),
                }
            } else {
                TackTarget::Point {
                    piece: form.target_piece.trim().to_owned(),
                    at: PVec2::new(
                        Self::parse_mm(&form.tx, "target X")?,
                        Self::parse_mm(&form.ty, "target Y")?,
                    ),
                }
            };
            Ok(Tack {
                id: form.id.trim().to_owned(),
                name: form.id.trim().to_owned(),
                piece_a: form.piece.trim().to_owned(),
                at_a: at,
                target,
            })
        })();
        let tack = match parsed {
            Ok(tack) => tack,
            Err(err) => {
                self.status_message = format!("Could not add tack: {err}");
                return;
            }
        };
        if let Err(err) = add_tack(&mut self.pattern, tack) {
            self.status_message = format!("Could not add tack: {err}");
            return;
        }
        self.modal = None;
        self.on_pattern_edited("Added tack");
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
        }
        self.tack_form = TackForm {
            id,
            piece,
            ax,
            ay,
            target_piece,
            mode_line,
            tx,
            ty,
            lx1,
            ly1,
            lx2,
            ly2,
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
        }
        let mut action = Action::None;
        let title = match kind {
            ModalKind::Open => "Open pattern",
            ModalKind::Save => "Save pattern",
            ModalKind::New => "New pattern",
            ModalKind::AddSewing => "Sew two seams",
            ModalKind::ExportObj => "Export OBJ",
            ModalKind::AddTack => "Add tack",
            ModalKind::AddPleat => "Add pleat",
        };
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(420.0)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                match kind {
                    ModalKind::New => {
                        ui.label(RichText::new("Start from a built-in template").color(MUTED));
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
                    ModalKind::Open | ModalKind::Save | ModalKind::ExportObj => {
                        let hint = match kind {
                            ModalKind::Open => "Pattern file path",
                            ModalKind::Save => "Destination .muslin path",
                            _ => "Destination .obj path",
                        };
                        ui.label(RichText::new(hint).color(MUTED));
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.modal_path)
                                .desired_width(f32::INFINITY)
                                .font(FontId::new(12.5, FontFamily::Monospace)),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let label = match kind {
                                ModalKind::Open => "Open",
                                ModalKind::Save => "Save",
                                _ => "Export",
                            };
                            if action_button(ui, "check", label, true, true).clicked() {
                                action = match kind {
                                    ModalKind::Open => Action::Open,
                                    ModalKind::Save => Action::Save,
                                    _ => Action::ExportObj,
                                };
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
                            .color(MUTED),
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
                            ui.label(RichText::new(label).size(11.5).color(FAINT));
                            ui.add(
                                egui::TextEdit::singleline(value)
                                    .desired_width(f32::INFINITY)
                                    .font(FontId::new(12.0, FontFamily::Monospace)),
                            );
                        }
                        ui.checkbox(&mut self.tack_form.mode_line, "Target is a line");
                        let target_fields: Vec<(&str, &mut String)> = if self.tack_form.mode_line {
                            vec![
                                ("Line start X", &mut self.tack_form.lx1),
                                ("Line start Y", &mut self.tack_form.ly1),
                                ("Line end X", &mut self.tack_form.lx2),
                                ("Line end Y", &mut self.tack_form.ly2),
                            ]
                        } else {
                            vec![
                                ("Target X", &mut self.tack_form.tx),
                                ("Target Y", &mut self.tack_form.ty),
                            ]
                        };
                        for (label, value) in target_fields {
                            ui.label(RichText::new(label).size(11.5).color(FAINT));
                            ui.add(
                                egui::TextEdit::singleline(value)
                                    .desired_width(f32::INFINITY)
                                    .font(FontId::new(12.0, FontFamily::Monospace)),
                            );
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if action_button(ui, "check", "Add tack", true, true).clicked() {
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
                                .color(MUTED),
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
                        ];
                        for (label, value) in fields {
                            ui.label(RichText::new(label).size(11.5).color(FAINT));
                            ui.add(
                                egui::TextEdit::singleline(value)
                                    .desired_width(f32::INFINITY)
                                    .font(FontId::new(12.0, FontFamily::Monospace)),
                            );
                        }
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
                            .color(MUTED),
                        );
                        ui.add_space(8.0);
                        let fields = [
                            ("Piece A", &mut self.sewing_form.piece_a),
                            ("Seam A", &mut self.sewing_form.seam_a),
                            ("Piece B", &mut self.sewing_form.piece_b),
                            ("Seam B", &mut self.sewing_form.seam_b),
                        ];
                        for (label, value) in fields {
                            ui.label(RichText::new(label).size(11.5).color(FAINT));
                            ui.add(
                                egui::TextEdit::singleline(value)
                                    .desired_width(f32::INFINITY)
                                    .font(FontId::new(12.5, FontFamily::Monospace)),
                            );
                        }
                        ui.checkbox(&mut self.sewing_form.reverse_b, "Reverse seam B");
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if action_button(ui, "scissors", "Add sewing", true, true).clicked() {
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
                self.open_path(&path);
            }
            Action::Save => {
                let path = self.modal_path.clone();
                self.save_path(&path);
            }
            Action::New(kind) => {
                let pattern = create_pattern(kind, None);
                self.pattern_path = None;
                self.modal = None;
                self.replace_pattern(pattern, !self.headless);
                self.view.initialized = false;
            }
            Action::AddSewing => self.add_sewing_from_form(),
            Action::ExportObj => {
                let path = self.modal_path.clone();
                self.export_obj_path(&path);
            }
            Action::AddTack => self.add_tack_from_form(),
            Action::AddPleat => self.add_pleat_from_form(),
        }
    }

    fn draw_top_bar(&mut self, ctx: &egui::Context, central_width: f32) {
        egui::TopBottomPanel::top("muslin-top")
            .exact_height(TOP_BAR_HEIGHT)
            .frame(
                egui::Frame::new()
                    .fill(SURFACE)
                    .inner_margin(egui::Margin::symmetric(16, 0)),
            )
            .show(ctx, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(central_width, TOP_BAR_HEIGHT),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let (mark_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                        draw_mark(ui.painter(), mark_rect.center(), 10.5);
                        ui.add_space(2.0);
                        ui.label(RichText::new("Muslin").size(15.0).strong().color(TEXT));
                        pill(ui, "v0.4.0", MUTED);
                        ui.add_space(12.0);
                        ui.separator();
                        ui.add_space(12.0);
                        ui.label(RichText::new(&self.pattern.name).size(13.5).color(TEXT));
                        if self.pattern_path.is_some() {
                            ui.label(RichText::new("saved").size(11.0).color(FAINT));
                        }
                        if self.design_draft.is_some() {
                            pill(ui, "DESIGN DRAFT", WARNING);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            match self.sim_status {
                                SimStatus::Running => {
                                    pill(ui, "SIMULATING", WARNING);
                                }
                                SimStatus::Done if self.sim_stale => {
                                    pill(ui, "NEEDS RE-RUN", WARNING);
                                }
                                SimStatus::Done => {
                                    pill(ui, "SIMULATED", SUCCESS);
                                }
                                SimStatus::Error => {
                                    pill(ui, "ERROR", DANGER);
                                }
                                SimStatus::Idle => {
                                    pill(ui, "NOT SIMULATED", MUTED);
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
                            ui.add_space(6.0);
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
                            ui.add_space(6.0);
                            if icon_button(ui, "save", "Save pattern", false, true).clicked() {
                                self.modal = Some(ModalKind::Save);
                                self.modal_path = self
                                    .pattern_path
                                    .as_ref()
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_else(|| "examples/tshirt.muslin".to_owned());
                            }
                            if icon_button(ui, "folder-open", "Open pattern", false, true).clicked()
                            {
                                self.modal = Some(ModalKind::Open);
                                self.modal_path = "examples/tshirt.muslin".to_owned();
                            }
                            if icon_button(ui, "file-plus", "New pattern", false, true).clicked() {
                                self.modal = Some(ModalKind::New);
                            }
                        });
                    },
                );
            });
    }

    fn draw_status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("muslin-status")
            .exact_height(BOTTOM_BAR_HEIGHT)
            .frame(
                egui::Frame::new()
                    .fill(SURFACE)
                    .inner_margin(egui::Margin::symmetric(12, 0)),
            )
            .show(ctx, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), BOTTOM_BAR_HEIGHT),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.label(RichText::new(&self.status_message).size(11.0).color(MUTED));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let adapter = if self.viewport_adapter.is_empty() {
                                "wgpu viewport"
                            } else {
                                self.viewport_adapter.as_str()
                            };
                            ui.label(RichText::new(adapter).size(10.5).color(FAINT));
                            ui.add_space(12.0);
                            ui.label(RichText::new(self.tool.hint()).size(10.5).color(FAINT));
                        });
                    },
                );
            });
    }

    fn draw_rail(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("muslin-rail")
            .exact_width(RAIL_WIDTH)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(SURFACE)
                    .inner_margin(egui::Margin::symmetric(8, 10)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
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
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(10.0);
                    if icon_button(ui, "zoom-in", "Zoom in", false, true).clicked() {
                        self.view.zoom = (self.view.zoom * 1.2).clamp(0.05, 8.0);
                    }
                    if icon_button(ui, "zoom-out", "Zoom out", false, true).clicked() {
                        self.view.zoom = (self.view.zoom / 1.2).clamp(0.05, 8.0);
                    }
                    if icon_button(ui, "maximize-2", "Fit pattern", false, true).clicked() {
                        self.view.initialized = false;
                    }
                });
            });
    }

    fn draw_inspector(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("muslin-inspector")
            .exact_width(INSPECTOR_WIDTH)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(SURFACE)
                    .inner_margin(egui::Margin::symmetric(12, 12)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.inspector_contents(ui);
                    });
            });
    }

    fn inspector_contents(&mut self, ui: &mut Ui) {
        self.design_panel(ui);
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
            .fill(SURFACE_2)
            .stroke(Stroke::new(1.0_f32, LINE))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                for (index, (name, id, color, selected)) in pieces.iter().enumerate() {
                    let (rect, response) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
                    let painter = ui.painter();
                    if *selected {
                        painter.rect_filled(rect, CornerRadius::same(6), SURFACE_3);
                    } else if response.hovered() {
                        painter.rect_filled(rect, CornerRadius::same(6), alpha(SURFACE_3, 140));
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
                        FontId::new(12.5, FontFamily::Proportional),
                        if *selected { TEXT } else { MUTED },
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
                        FontId::new(9.5, FontFamily::Monospace),
                        FAINT,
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

        ui.add_space(10.0);
        section_label(ui, "Sewing");
        let relations: Vec<(String, String, bool)> = self
            .pattern
            .sewing
            .iter()
            .enumerate()
            .map(|(i, rel)| {
                let detail = format!(
                    "{}.{} to {}.{}",
                    rel.a.piece, rel.a.seam, rel.b.piece, rel.b.seam
                );
                let detail = if detail.chars().count() > 32 {
                    format!("{}...", detail.chars().take(29).collect::<String>())
                } else {
                    detail
                };
                (rel.name.clone(), detail, self.selected_sewing == Some(i))
            })
            .collect();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{} mapped seams", relations.len()))
                    .size(11.5)
                    .color(MUTED),
            );
        });
        let mut clicked_sewing = None;
        egui::Frame::new()
            .fill(SURFACE_2)
            .stroke(Stroke::new(1.0_f32, LINE))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                if relations.is_empty() {
                    ui.label(
                        RichText::new("No sewing relations yet.")
                            .size(11.5)
                            .color(FAINT),
                    );
                }
                egui::ScrollArea::vertical()
                    .id_salt("sewing-scroll")
                    .max_height(176.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (index, (name, detail, selected)) in relations.iter().enumerate() {
                            let (rect, response) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 34.0),
                                Sense::click(),
                            );
                            let painter = ui.painter_at(rect);
                            if *selected {
                                painter.rect_filled(rect, CornerRadius::same(6), SURFACE_3);
                                painter.rect_stroke(
                                    rect,
                                    CornerRadius::same(6),
                                    Stroke::new(1.0_f32, LINE_STRONG),
                                    StrokeKind::Inside,
                                );
                            } else if response.hovered() {
                                painter.rect_filled(
                                    rect,
                                    CornerRadius::same(6),
                                    alpha(SURFACE_3, 140),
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
                                if *selected { INFO } else { FAINT },
                                1.4,
                            );
                            painter.text(
                                Pos2::new(rect.left() + 29.0, rect.center().y - 7.0),
                                Align2::LEFT_CENTER,
                                name,
                                FontId::new(11.5, FontFamily::Proportional),
                                if *selected { TEXT } else { MUTED },
                            );
                            painter.text(
                                Pos2::new(rect.left() + 29.0, rect.center().y + 8.0),
                                Align2::LEFT_CENTER,
                                detail,
                                FontId::new(9.0, FontFamily::Monospace),
                                FAINT,
                            );
                            if response.clicked() {
                                clicked_sewing = Some(index);
                            }
                        }
                    });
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
                        };
                    }
                    self.modal = Some(ModalKind::AddSewing);
                }
            });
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

        ui.add_space(10.0);
        section_label(ui, "Physics");
        egui::Frame::new()
            .fill(SURFACE_2)
            .stroke(Stroke::new(1.0_f32, LINE))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.horizontal(|ui| {
                    draw_icon(
                        ui.painter(),
                        Rect::from_min_size(ui.cursor().min, Vec2::splat(14.0)),
                        "layers",
                        FAINT,
                        1.5,
                    );
                    ui.add_space(18.0);
                    ui.label(RichText::new("Fabric").size(11.5).color(MUTED));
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
                    .size(9.5)
                    .color(FAINT),
                );
                ui.add_space(2.0);
                let mut changed = false;
                changed |= ui
                    .add(
                        egui::Slider::new(&mut self.settings.wind_speed_m_s, 0.0..=20.0)
                            .text("Wind m/s")
                            .fixed_decimals(1),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut self.settings.wind_gust_m_s, 0.0..=20.0)
                            .text("Gust m/s")
                            .fixed_decimals(1),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut self.settings.wind_direction_deg, 0.0..=360.0)
                            .text("Wind dir °")
                            .fixed_decimals(0),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut self.settings.pressure_pa, -150.0..=150.0)
                            .text("Pressure Pa")
                            .fixed_decimals(0),
                    )
                    .changed();
                changed |= ui
                    .checkbox(
                        &mut self.settings.pressure_selected_only,
                        "Pressure on selected piece only",
                    )
                    .changed();
                changed |= ui
                    .checkbox(&mut self.settings.self_collision, "Self-collision")
                    .changed();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Layer gap").size(11.5).color(MUTED));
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
                if changed {
                    self.mark_config_changed(
                        "Physics settings changed. Re-run to apply.".to_owned(),
                    );
                }
            });

        ui.add_space(10.0);
        section_label(ui, "Layers, tacks & pleats");
        egui::Frame::new()
            .fill(SURFACE_2)
            .stroke(Stroke::new(1.0_f32, LINE))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                let selected_piece = self
                    .selected_piece
                    .and_then(|index| self.pattern.pieces.get(index))
                    .map(|piece| (piece.id.clone(), piece.name.clone(), piece.layer));
                if let Some((id, name, layer)) = selected_piece {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{name} layer"))
                                .size(11.5)
                                .color(MUTED),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut value = layer;
                            let response =
                                ui.add(egui::DragValue::new(&mut value).range(-10..=10).speed(0.1));
                            if response.changed() && value != layer {
                                match set_piece_layer(&mut self.pattern, &id, value) {
                                    Ok(()) => {
                                        self.on_pattern_edited(&format!(
                                            "Set {id} layer to {value}"
                                        ));
                                    }
                                    Err(err) => {
                                        self.status_message = format!("Could not set layer: {err}");
                                    }
                                }
                            }
                        });
                    });
                } else {
                    ui.label(
                        RichText::new("Select a piece to edit its layer.")
                            .size(11.0)
                            .color(FAINT),
                    );
                }
                let mut remove_tack_id: Option<String> = None;
                let tacks: Vec<(String, String, String)> = self
                    .pattern
                    .tacks
                    .iter()
                    .map(|tack| {
                        let target = match &tack.target {
                            TackTarget::Point { piece, .. } => format!("{piece} point"),
                            TackTarget::Line { piece, .. } => format!("{piece} line"),
                        };
                        (tack.id.clone(), tack.name.clone(), target)
                    })
                    .collect();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} tacks", tacks.len()))
                            .size(11.0)
                            .color(MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if action_button(ui, "plus", "Add", false, !self.pattern.pieces.is_empty())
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
                                            .size(10.5)
                                            .color(MUTED),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if icon_button(ui, "trash-2", "Remove tack", false, true)
                                            .clicked()
                                        {
                                            remove_tack_id = Some(id.clone());
                                        }
                                    });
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
                let mut remove_pleat_id: Option<String> = None;
                let pleats: Vec<(String, String, f64, f64)> = self
                    .pattern
                    .pleats
                    .iter()
                    .map(|pleat| {
                        (
                            pleat.id.clone(),
                            pleat.piece.clone(),
                            pleat.width_mm,
                            pleat.depth_mm,
                        )
                    })
                    .collect();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} pleats", pleats.len()))
                            .size(11.0)
                            .color(MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if action_button(ui, "plus", "Add", false, !self.pattern.pieces.is_empty())
                            .clicked()
                        {
                            self.open_add_pleat_modal();
                        }
                    });
                });
                if !pleats.is_empty() {
                    egui::ScrollArea::vertical()
                        .id_salt("pleats-scroll")
                        .max_height(84.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (id, piece, width, depth) in &pleats {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{piece} · {width:.0} × {depth:.0} mm"
                                        ))
                                        .size(10.5)
                                        .color(MUTED),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if icon_button(ui, "trash-2", "Remove pleat", false, true)
                                            .clicked()
                                        {
                                            remove_pleat_id = Some(id.clone());
                                        }
                                    });
                                });
                            }
                        });
                }
                if let Some(id) = remove_pleat_id {
                    match remove_pleat(&mut self.pattern, &id) {
                        Ok(()) => self.on_pattern_edited(&format!("Removed pleat '{id}'")),
                        Err(err) => {
                            self.status_message = format!("Could not remove pleat: {err}");
                        }
                    }
                }
            });

        ui.add_space(10.0);
        section_label(ui, "Avatar");
        egui::Frame::new()
            .fill(SURFACE_2)
            .stroke(Stroke::new(1.0_f32, LINE))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Size").size(11.5).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let before = self.settings.body_size;
                        egui::ComboBox::from_id_salt("body-size-select")
                            .selected_text(self.settings.body_size.label())
                            .width(140.0)
                            .show_ui(ui, |ui| {
                                for size in [BodySize::Small, BodySize::Medium, BodySize::Large] {
                                    ui.selectable_value(
                                        &mut self.settings.body_size,
                                        size,
                                        size.label(),
                                    );
                                }
                            });
                        changed |= before != self.settings.body_size;
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Pose").size(11.5).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let before = self.settings.body_pose;
                        egui::ComboBox::from_id_salt("body-pose-select")
                            .selected_text(self.settings.body_pose.label())
                            .width(140.0)
                            .show_ui(ui, |ui| {
                                for pose in [
                                    BodyPose::APose,
                                    BodyPose::TPose,
                                    BodyPose::ArmsDown,
                                    BodyPose::Sitting,
                                ] {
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
                let spec = AvatarSpec::resolve(self.settings.body_size, self.settings.body_pose);
                ui.label(
                    RichText::new(format!(
                        "{:.0} cm · chest {:.0} · waist {:.0} · hip {:.0} cm",
                        spec.measurements.height_cm,
                        spec.measurements.chest_cm,
                        spec.measurements.waist_cm,
                        spec.measurements.hip_cm
                    ))
                    .size(10.5)
                    .color(FAINT),
                );
                if changed {
                    self.mark_config_changed(
                        "Avatar size or pose changed. Re-run to apply.".to_owned(),
                    );
                }
            });

        ui.add_space(10.0);
        section_label(ui, "Simulation");
        egui::Frame::new()
            .fill(SURFACE_2)
            .stroke(Stroke::new(1.0_f32, LINE))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    match self.sim_status {
                        SimStatus::Running => pill(ui, "RUNNING", WARNING),
                        SimStatus::Done if self.sim_stale => pill(ui, "STALE", WARNING),
                        SimStatus::Done => pill(ui, "READY", SUCCESS),
                        SimStatus::Error => pill(ui, "ERROR", DANGER),
                        SimStatus::Idle => pill(ui, "IDLE", MUTED),
                    };
                    if Self::uses_avatar(&self.pattern) {
                        pill(ui, "AVATAR", INFO);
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
                            ui.label(RichText::new(label).size(11.5).color(MUTED));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(value)
                                        .font(FontId::new(11.5, FontFamily::Monospace))
                                        .color(TEXT),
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
                        .size(11.5)
                        .color(MUTED),
                    );
                } else if let Some(err) = &self.sim_error {
                    ui.label(RichText::new(err).size(11.5).color(DANGER));
                } else {
                    ui.label(
                        RichText::new("No simulation result yet. Run the solver to see the garment on the avatar.")
                            .size(11.5)
                            .color(MUTED),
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
                if action_button(ui, "download", "Export OBJ", false, self.result.is_some()).clicked()
                {
                    self.modal = Some(ModalKind::ExportObj);
                    self.modal_path = self
                        .pattern_path
                        .as_ref()
                        .map(|p| p.with_extension("obj").display().to_string())
                        .unwrap_or_else(|| "tshirt.obj".to_owned());
                }
            });
    }

    fn draw_central(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::same(0)),
            )
            .show(ctx, |ui| {
                let avail = ui.available_size();
                match self.mode {
                    ViewMode::Studio => {
                        let left_w = (avail.x * STUDIO_SPLIT).floor();
                        let right_w = avail.x - left_w;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.allocate_ui_with_layout(
                                Vec2::new(left_w, avail.y),
                                Layout::top_down(Align::Min),
                                |ui| self.draw_2d(ui, Vec2::new(left_w, avail.y)),
                            );
                            ui.allocate_ui_with_layout(
                                Vec2::new(right_w, avail.y),
                                Layout::top_down(Align::Min),
                                |ui| self.draw_3d_column(ui, Vec2::new(right_w, avail.y)),
                            );
                        });
                    }
                    ViewMode::View3d => {
                        ui.allocate_ui_with_layout(avail, Layout::top_down(Align::Min), |ui| {
                            self.draw_3d_column(ui, avail)
                        });
                    }
                    ViewMode::View2d => {
                        ui.allocate_ui_with_layout(avail, Layout::top_down(Align::Min), |ui| {
                            self.draw_2d(ui, avail)
                        });
                    }
                }
            });
    }

    fn draw_3d_column(&mut self, ui: &mut Ui, size: Vec2) {
        let view_size = Vec2::new(size.x, (size.y - TIMELINE_HEIGHT).max(1.0));
        let (rect, response) = ui.allocate_exact_size(view_size, Sense::click_and_drag());
        let ppp = ui.ctx().pixels_per_point();
        let px = [
            ((rect.width() * ppp).round() as u32).max(1),
            ((rect.height() * ppp).round() as u32).max(1),
        ];
        self.ensure_viewport_texture(ui.ctx(), px);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, BG);
        if let Some(texture) = &self.viewport_texture {
            painter.image(
                texture.id(),
                rect,
                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                Color32::WHITE,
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
                MUTED,
            );
        }
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
        // Top-left chip with viewport label.
        let chip_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 12.0, rect.top() + 12.0),
            Vec2::new(150.0, 26.0),
        );
        painter.rect_filled(chip_rect, CornerRadius::same(8), alpha(BG, 200));
        painter.rect_stroke(
            chip_rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, alpha(LINE_STRONG, 200)),
            StrokeKind::Inside,
        );
        draw_icon(
            &painter,
            Rect::from_center_size(
                Pos2::new(chip_rect.left() + 16.0, chip_rect.center().y),
                Vec2::splat(14.0),
            ),
            "rotate-3d",
            MUTED,
            1.5,
        );
        painter.text(
            Pos2::new(chip_rect.left() + 28.0, chip_rect.center().y),
            Align2::LEFT_CENTER,
            "3D viewport",
            FontId::new(11.5, FontFamily::Proportional),
            MUTED,
        );
        // Overlay toggles at the top-right.
        let buttons = [
            ("rotate-ccw", "Reset camera"),
            (
                if self.show_avatar { "eye" } else { "eye-off" },
                "Toggle avatar",
            ),
            ("layers", "Toggle floor and grid"),
        ];
        let mut bx = rect.right() - 12.0 - 28.0;
        let mut toggle_actions: Vec<usize> = Vec::new();
        for (index, (icon, tip)) in buttons.iter().enumerate() {
            let button_rect =
                Rect::from_min_size(Pos2::new(bx, rect.top() + 12.0), Vec2::splat(28.0));
            let id = ui.id().with(("viewport-toggle", index));
            let resp = ui.interact(button_rect, id, Sense::click());
            let bg = if resp.hovered() {
                alpha(SURFACE_3, 230)
            } else {
                alpha(BG, 190)
            };
            painter.rect_filled(button_rect, CornerRadius::same(8), bg);
            painter.rect_stroke(
                button_rect,
                CornerRadius::same(8),
                Stroke::new(1.0_f32, alpha(LINE_STRONG, 200)),
                StrokeKind::Inside,
            );
            let active_toggle = index > 0;
            let color = if active_toggle {
                if index == 1 && self.show_avatar || index == 2 && self.show_floor {
                    TEXT
                } else {
                    FAINT
                }
            } else {
                MUTED
            };
            draw_icon(&painter, button_rect.shrink(7.0), icon, color, 1.5);
            let clicked = resp.clicked();
            let _ = resp.on_hover_text(*tip);
            if clicked {
                toggle_actions.push(index);
            }
            bx -= 34.0;
        }
        // Orbit and zoom interaction.
        if response.dragged() {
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
        for action in toggle_actions {
            match action {
                0 => {
                    self.camera = Camera::default();
                    self.viewport_dirty = true;
                }
                1 => {
                    self.show_avatar = !self.show_avatar;
                    self.viewport_dirty = true;
                }
                _ => {
                    self.show_floor = !self.show_floor;
                    self.viewport_dirty = true;
                }
            }
        }
        if !self.viewport_adapter.is_empty() {
            painter.text(
                Pos2::new(rect.left() + 14.0, rect.bottom() - 14.0),
                Align2::LEFT_BOTTOM,
                format!(
                    "Drag to orbit  |  Scroll to zoom  |  {}",
                    self.viewport_adapter
                ),
                FontId::new(10.0, FontFamily::Monospace),
                alpha(MUTED, 190),
            );
        }
        self.draw_timeline(ui, Vec2::new(size.x, TIMELINE_HEIGHT));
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

    fn draw_timeline(&mut self, ui: &mut Ui, size: Vec2) {
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.add_space(10.0);
            let has_frames = !self.frames.is_empty();
            if icon_button(
                ui,
                if self.playing { "pause" } else { "play" },
                if self.playing {
                    "Pause timeline"
                } else {
                    "Play timeline"
                },
                self.playing,
                self.frames.len() > 1,
            )
            .clicked()
            {
                self.playing = !self.playing;
                self.play_accum = 0.0;
            }
            if icon_button(
                ui,
                "skip-back",
                "Previous frame",
                false,
                self.frames.len() > 1,
            )
            .clicked()
                && !self.frames.is_empty()
            {
                self.current_frame = self.current_frame.saturating_sub(1);
                self.playing = false;
                self.viewport_dirty = true;
            }
            if icon_button(
                ui,
                "skip-forward",
                "Next frame",
                false,
                self.frames.len() > 1,
            )
            .clicked()
                && !self.frames.is_empty()
            {
                self.current_frame = (self.current_frame + 1).min(self.frames.len() - 1);
                self.playing = false;
                self.viewport_dirty = true;
            }
            let label = if has_frames {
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
            let label_galley = ui.painter().layout_no_wrap(
                label.clone(),
                FontId::new(11.0, FontFamily::Monospace),
                MUTED,
            );
            let label_w = label_galley.size().x + 16.0;
            let remaining = (ui.available_width() - label_w - 10.0).max(40.0);
            let (track_rect, response) = ui.allocate_exact_size(
                Vec2::new(remaining, TIMELINE_HEIGHT),
                Sense::click_and_drag(),
            );
            let painter = ui.painter();
            let line_y = track_rect.center().y;
            let line_rect = Rect::from_min_max(
                Pos2::new(track_rect.left() + 8.0, line_y - 2.0),
                Pos2::new(track_rect.right() - 8.0, line_y + 2.0),
            );
            painter.rect_filled(line_rect, CornerRadius::same(2), SURFACE_3);
            let count = self.frames.len();
            if count > 1 {
                let frac = self.current_frame as f32 / (count - 1) as f32;
                let knob_x = line_rect.left() + frac * line_rect.width();
                let filled = Rect::from_min_max(
                    line_rect.min,
                    Pos2::new(knob_x.max(line_rect.left() + 2.0), line_rect.max.y),
                );
                painter.rect_filled(filled, CornerRadius::same(2), BRAND);
                painter.circle_filled(Pos2::new(knob_x, line_y), 7.0, BRAND);
                painter.circle_stroke(Pos2::new(knob_x, line_y), 7.0, Stroke::new(2.0_f32, BG));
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
                    WARNING,
                );
            }
            ui.add_space(8.0);
            ui.label(
                RichText::new(label)
                    .font(FontId::new(11.0, FontFamily::Monospace))
                    .color(MUTED),
            );
        });
    }

    fn draw_2d(&mut self, ui: &mut Ui, size: Vec2) {
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        self.canvas_rect = rect;
        if !self.view.initialized {
            self.fit_view(rect);
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(0x0E, 0x0E, 0x10));
        self.draw_grid(&painter, rect);
        self.draw_pattern(&painter, rect);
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
            let avail_h = (rect.height() - 92.0).max(80.0) as f64;
            self.view.zoom = (avail_w / w).min(avail_h / h).clamp(0.03, 3.0) as f32;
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

    fn draw_grid(&self, painter: &egui::Painter, rect: Rect) {
        let zoom = self.view.zoom as f64;
        let target_px = 90.0_f64;
        let raw = target_px / zoom;
        let pow = 10.0_f64.powf(raw.log10().floor());
        let step = if raw / pow < 2.0 {
            2.0 * pow
        } else if raw / pow < 5.0 {
            5.0 * pow
        } else {
            10.0 * pow
        };
        let min_world = self.screen_to_world(rect, rect.left_bottom());
        let max_world = self.screen_to_world(rect, rect.right_top());
        let start_x = (min_world.x / step).floor() * step;
        let mut x = start_x;
        while x <= max_world.x {
            let sx = self.world_to_screen(rect, PVec2::new(x, 0.0)).x;
            let is_zero = x.abs() < step * 0.01;
            let color = if is_zero {
                alpha(LINE_STRONG, 120)
            } else {
                alpha(LINE, 90)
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
                alpha(LINE_STRONG, 120)
            } else {
                alpha(LINE, 90)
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
                            INFO,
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
                    BG,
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
                    alpha(WARNING, 210),
                    2.0,
                );
            }
            // Internal lines.
            for line in &piece.internal_lines {
                let pts: Vec<Pos2> = sample_path(&line.path, 16)
                    .iter()
                    .map(|&p| self.world_to_screen(rect, p))
                    .collect();
                let (color, width) = match line.kind {
                    InternalLineKind::Grainline => (FAINT, 1.2_f32),
                    InternalLineKind::Dart => (WARNING, 1.6_f32),
                    InternalLineKind::Guide => (INFO, 1.4_f32),
                };
                stroke_polyline_dashed(
                    painter,
                    &pts,
                    Stroke::new(width, color),
                    line.kind == InternalLineKind::Grainline,
                );
            }
            // Outline.
            let selected = self.selected_piece == Some(index);
            let outline_color = if selected { BRAND } else { LINE_STRONG };
            let outline_width = if selected { 2.0_f32 } else { 1.4_f32 };
            if screen.len() >= 2 {
                painter.add(Shape::line(
                    screen,
                    Stroke::new(outline_width, outline_color),
                ));
            }
            // Piece name near centroid.
            if poly.len() >= 3 {
                let centroid = polygon_centroid(&poly);
                let pos = self.world_to_screen(rect, centroid);
                painter.text(
                    pos + Vec2::new(0.0, 18.0),
                    Align2::CENTER_CENTER,
                    &piece.id,
                    FontId::new(10.5, FontFamily::Monospace),
                    alpha(MUTED, 190),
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
                if start_sel { INFO } else { BRAND },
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
                    painter.circle_stroke(pos, 7.5, Stroke::new(1.5_f32, INFO));
                }
                painter.circle_filled(
                    pos,
                    if sel { 4.6 } else { 3.2 },
                    if sel { BRAND } else { alpha(TEXT, 210) },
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
                        let handle_color = alpha(INFO, 120);
                        painter.line_segment([p0, p1], Stroke::new(1.0_f32, handle_color));
                        painter.line_segment([p3, p2], Stroke::new(1.0_f32, handle_color));
                        painter.rect_filled(
                            Rect::from_center_size(p1, Vec2::splat(4.5)),
                            CornerRadius::same(2),
                            alpha(INFO, 190),
                        );
                        painter.rect_filled(
                            Rect::from_center_size(p2, Vec2::splat(4.5)),
                            CornerRadius::same(2),
                            alpha(INFO, 190),
                        );
                    }
                }
            }
        }
        if let (Some(start), Some(end)) = (self.line_drag_start, self.line_drag_preview) {
            let color = match self.tool {
                Tool::Dart => WARNING,
                Tool::Grainline => FAINT,
                _ => INFO,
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

    fn draw_canvas_chrome(&self, painter: &egui::Painter, rect: Rect) {
        let chip_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 12.0, rect.top() + 12.0),
            Vec2::new(142.0, 26.0),
        );
        painter.rect_filled(chip_rect, CornerRadius::same(8), alpha(BG, 200));
        painter.rect_stroke(
            chip_rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, alpha(LINE_STRONG, 200)),
            StrokeKind::Inside,
        );
        draw_icon(
            painter,
            Rect::from_center_size(
                Pos2::new(chip_rect.left() + 16.0, chip_rect.center().y),
                Vec2::splat(14.0),
            ),
            "spline",
            MUTED,
            1.5,
        );
        painter.text(
            Pos2::new(chip_rect.left() + 28.0, chip_rect.center().y),
            Align2::LEFT_CENTER,
            format!("Pattern  {}%", (self.view.zoom * 100.0).round() as i32),
            FontId::new(11.5, FontFamily::Proportional),
            MUTED,
        );
        if let Some(world) = self.pointer_world {
            painter.text(
                Pos2::new(rect.right() - 14.0, rect.top() + 14.0),
                Align2::RIGHT_TOP,
                format!("x {:.0}  y {:.0} mm", world.x, world.y),
                FontId::new(10.5, FontFamily::Monospace),
                alpha(FAINT, 220),
            );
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
                        if let Some(hit) = self.hit_vertex(rect, pos) {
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
                        }
                    }
                    Tool::InternalLine | Tool::Dart | Tool::Grainline => {
                        self.line_drag_start = Some(world);
                        self.line_drag_preview = Some(world);
                    }
                    _ => {}
                }
            }
        }

        if response.dragged() {
            if let Some(pos) = response.interact_pointer_pos() {
                let world = self.screen_to_world(rect, pos);
                if let Some(vertex) = self.drag_point.clone() {
                    if let Some(piece) = self.pattern.pieces.get(vertex.piece) {
                        let piece_id = piece.id.clone();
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
                } else if self.line_drag_start.is_some() {
                    self.line_drag_preview = Some(world);
                }
            }
        }

        if response.drag_stopped() {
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
                self.handle_canvas_click(pos, world);
            }
        }
    }

    fn handle_canvas_click(&mut self, pos: Pos2, world: PVec2) {
        match self.tool {
            Tool::Select => {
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
        match add_internal_line(&mut self.pattern, &piece_id, &id, name, kind, start, end) {
            Ok(()) => {
                self.on_pattern_edited(&format!("Added {name} '{id}' on '{piece_id}'"));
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
        if self.modal.is_some() || ctx.wants_keyboard_input() || self.headless {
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
    }

    /// Draw and update the whole editor for one frame.
    pub fn ui(&mut self, ctx: &egui::Context) {
        self.poll_simulation(ctx);
        self.tick_playback(ctx);
        self.handle_shortcuts(ctx);
        let central_width = ctx.screen_rect().width() - RAIL_WIDTH - INSPECTOR_WIDTH;
        self.draw_modal(ctx);
        self.draw_top_bar(ctx, central_width);
        self.draw_status_bar(ctx);
        self.draw_rail(ctx);
        self.draw_inspector(ctx);
        self.draw_central(ctx);
        if self.sim_running() || self.playing {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }
}

impl eframe::App for MuslinApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ui(ctx);
    }
}

fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

fn piece_color(index: usize) -> Color32 {
    const COLORS: [Color32; 4] = [
        Color32::from_rgb(0xD8, 0xC3, 0xA5),
        Color32::from_rgb(0xCB, 0xB6, 0x97),
        Color32::from_rgb(0xAA, 0xB8, 0xC1),
        Color32::from_rgb(0xA3, 0xB8, 0xA0),
    ];
    COLORS[index % COLORS.len()]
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
