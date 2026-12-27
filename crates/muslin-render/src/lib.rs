//! wgpu 3D studio renderer for Muslin.
//!
//! The same renderer runs in the desktop editor and in `muslin render-3d`. It needs no window
//! or display server: it creates a wgpu device, renders into an offscreen texture, reads the
//! pixels back, and writes a PNG. On machines with no GPU it uses software Vulkan (lavapipe).
//!
//! Fabric materials are procedural. The shader generates twill, rib, wool, leather grain, and
//! organza weave patterns from pattern-space coordinates. No external image assets are used.

use bytemuck::{Pod, Zeroable};
use muslin_core::avatar::{
    mannequin_custom, AvatarMeasurements, BodyPose, BodyPrimitive, BodySize, PoseBlend,
};
use muslin_core::body::ImportedAvatar;
use muslin_core::{
    FabricKind, ResultPieceRegion, ResultSeamLine, ResultTack, ResultTackTarget, ResultTrim,
    SimulationResult, Vec2, Vec3,
};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// Camera framing preset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CameraPreset {
    /// Front view (yaw 0, pitch 0).
    Front,
    /// Back view (yaw 180, pitch 0).
    Back,
    /// Side view (yaw 90, pitch 0).
    Side,
    /// Three-quarter view (yaw 24, pitch 7).
    #[default]
    ThreeQuarter,
}

impl CameraPreset {
    /// All presets in display order.
    pub const ALL: [CameraPreset; 4] = [
        CameraPreset::Front,
        CameraPreset::Back,
        CameraPreset::Side,
        CameraPreset::ThreeQuarter,
    ];

    /// Stable lowercase identifier used in CLI and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Back => "back",
            Self::Side => "side",
            Self::ThreeQuarter => "three-quarter",
        }
    }

    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Front => "Front",
            Self::Back => "Back",
            Self::Side => "Side",
            Self::ThreeQuarter => "Three-quarter",
        }
    }
}

impl fmt::Display for CameraPreset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CameraPreset {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "front" => Ok(Self::Front),
            "back" => Ok(Self::Back),
            "side" | "left" | "right" => Ok(Self::Side),
            "three-quarter" | "threequarter" | "3q" | "three_quarter" => Ok(Self::ThreeQuarter),
            other => Err(format!(
                "unknown camera preset '{other}' (expected front, back, side, or three-quarter)"
            )),
        }
    }
}

/// Studio lighting preset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LightingPreset {
    /// Warm key, cool fill, and rim light on a dark studio backdrop.
    #[default]
    StudioSoftbox,
    /// Low warm key with cool fill and a dusk backdrop.
    Dusk,
    /// Even neutral light for inspection.
    Neutral,
}

impl LightingPreset {
    /// All presets in display order.
    pub const ALL: [LightingPreset; 3] = [
        LightingPreset::StudioSoftbox,
        LightingPreset::Dusk,
        LightingPreset::Neutral,
    ];

    /// Stable lowercase identifier used in CLI and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::StudioSoftbox => "studio",
            Self::Dusk => "dusk",
            Self::Neutral => "neutral",
        }
    }

    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            Self::StudioSoftbox => "Studio softbox",
            Self::Dusk => "Dusk",
            Self::Neutral => "Neutral",
        }
    }
}

impl fmt::Display for LightingPreset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for LightingPreset {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "studio" | "softbox" | "studio-softbox" => Ok(Self::StudioSoftbox),
            "dusk" | "sunset" => Ok(Self::Dusk),
            "neutral" | "flat" => Ok(Self::Neutral),
            other => Err(format!(
                "unknown lighting preset '{other}' (expected studio, dusk, or neutral)"
            )),
        }
    }
}

/// Background style for the 3D viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackgroundStyle {
    /// Dark studio gradient with a soft glow.
    #[default]
    Studio,
    /// Mid-grey neutral gradient.
    Neutral,
    /// Light flat backdrop for clean showcase renders.
    Clean,
}

impl BackgroundStyle {
    /// All styles in display order.
    pub const ALL: [BackgroundStyle; 3] = [
        BackgroundStyle::Studio,
        BackgroundStyle::Neutral,
        BackgroundStyle::Clean,
    ];

    /// Stable lowercase identifier used in CLI and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Studio => "studio",
            Self::Neutral => "neutral",
            Self::Clean => "clean",
        }
    }

    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Studio => "Studio",
            Self::Neutral => "Neutral",
            Self::Clean => "Clean",
        }
    }
}

impl fmt::Display for BackgroundStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for BackgroundStyle {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "studio" => Ok(Self::Studio),
            "neutral" | "grey" | "gray" => Ok(Self::Neutral),
            "clean" | "light" | "showcase" => Ok(Self::Clean),
            other => Err(format!(
                "unknown background style '{other}' (expected studio, neutral, or clean)"
            )),
        }
    }
}

/// Floor style for the 3D viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FloorStyle {
    /// Floor with a studio grid and contact shadow.
    #[default]
    Grid,
    /// Plain floor with a contact shadow.
    Plain,
    /// No floor.
    None,
}

impl FloorStyle {
    /// All styles in display order.
    pub const ALL: [FloorStyle; 3] = [FloorStyle::Grid, FloorStyle::Plain, FloorStyle::None];

    /// Stable lowercase identifier used in CLI and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Grid => "grid",
            Self::Plain => "plain",
            Self::None => "none",
        }
    }

    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Grid => "Grid",
            Self::Plain => "Plain",
            Self::None => "None",
        }
    }
}

impl fmt::Display for FloorStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for FloorStyle {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "grid" => Ok(Self::Grid),
            "plain" | "shadow" => Ok(Self::Plain),
            "none" | "off" => Ok(Self::None),
            other => Err(format!(
                "unknown floor style '{other}' (expected grid, plain, or none)"
            )),
        }
    }
}

/// Orbit camera for the viewport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Horizontal orbit angle in degrees; 0 looks at the front (+Z side).
    pub yaw_deg: f32,
    /// Vertical orbit angle in degrees; positive looks from above.
    pub pitch_deg: f32,
    /// Distance from the target in metres.
    pub distance_m: f32,
    /// Look-at target in metres.
    pub target_m: [f32; 3],
    /// Vertical field of view in degrees.
    pub fov_deg: f32,
    /// Use an orthographic projection instead of perspective.
    pub orthographic: bool,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw_deg: 24.0,
            pitch_deg: 7.0,
            distance_m: 3.55,
            target_m: [0.0, 0.96, 0.0],
            fov_deg: 30.0,
            orthographic: false,
        }
    }
}

impl Camera {
    /// Build a camera from a named framing preset.
    pub fn preset(preset: CameraPreset) -> Self {
        let mut camera = Self::default();
        camera.apply_preset(preset);
        camera
    }

    /// Apply a framing preset while keeping the projection mode and field of view.
    pub fn apply_preset(&mut self, preset: CameraPreset) {
        match preset {
            CameraPreset::Front => {
                self.yaw_deg = 0.0;
                self.pitch_deg = 0.0;
            }
            CameraPreset::Back => {
                self.yaw_deg = 180.0;
                self.pitch_deg = 0.0;
            }
            CameraPreset::Side => {
                self.yaw_deg = 90.0;
                self.pitch_deg = 0.0;
            }
            CameraPreset::ThreeQuarter => {
                self.yaw_deg = 24.0;
                self.pitch_deg = 7.0;
            }
        }
    }

    /// Validate and normalise camera values for rendering.
    pub fn sanitized(self) -> Self {
        Self {
            yaw_deg: self.yaw_deg,
            pitch_deg: self.pitch_deg.clamp(-80.0, 80.0),
            distance_m: self.distance_m.clamp(0.4, 40.0),
            target_m: self.target_m,
            fov_deg: self.fov_deg.clamp(10.0, 80.0),
            orthographic: self.orthographic,
        }
    }

    /// Fit the camera to an axis-aligned bounding box, keeping yaw and pitch.
    pub fn fit_to_bounds(&mut self, min: [f32; 3], max: [f32; 3], aspect: f32) {
        let center = [
            (min[0] + max[0]) * 0.5,
            (min[1] + max[1]) * 0.5,
            (min[2] + max[2]) * 0.5,
        ];
        let half = [
            (max[0] - min[0]).abs() * 0.5,
            (max[1] - min[1]).abs() * 0.5,
            (max[2] - min[2]).abs() * 0.5,
        ];
        let radius = (half[0] * half[0] + half[1] * half[1] + half[2] * half[2])
            .sqrt()
            .max(0.15);
        self.target_m = center;
        let half_fov = (self.fov_deg.clamp(10.0, 80.0) * 0.5).to_radians();
        let aspect = aspect.max(0.1);
        let vertical = radius / half_fov.tan();
        let horizontal = radius / (half_fov.tan() * aspect);
        self.distance_m = (vertical.max(horizontal) * 1.18).clamp(0.4, 40.0);
    }

    /// Focus the camera on a point with a bounding radius.
    pub fn focus(&mut self, target: [f32; 3], radius: f32, aspect: f32) {
        let r = radius.max(0.05);
        self.fit_to_bounds(
            [target[0] - r, target[1] - r, target[2] - r],
            [target[0] + r, target[1] + r, target[2] + r],
            aspect,
        );
    }

    fn eye(&self) -> [f32; 3] {
        let yaw = self.yaw_deg.to_radians();
        let pitch = self.pitch_deg.to_radians();
        let d = self.distance_m;
        [
            self.target_m[0] + yaw.sin() * pitch.cos() * d,
            self.target_m[1] + pitch.sin() * d,
            self.target_m[2] + yaw.cos() * pitch.cos() * d,
        ]
    }
}

/// Procedural material values for one fabric preset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FabricMaterial {
    /// Base sRGB colour.
    pub base_color: [f32; 3],
    /// Surface roughness in [0.06, 1].
    pub roughness: f32,
    /// Metallic factor in [0, 1].
    pub metallic: f32,
    /// Sheen strength in [0, 1].
    pub sheen: f32,
    /// Procedural pattern identifier: 0 plain, 1 twill, 2 rib, 3 wool, 4 leather grain,
    /// 5 organza weave, 6 matte grain.
    pub pattern: f32,
}

/// Material preview values for a fabric preset. Patterns are generated in the shader.
pub fn fabric_material(kind: FabricKind) -> FabricMaterial {
    match kind {
        FabricKind::CottonPoplin => FabricMaterial {
            base_color: [0.86, 0.82, 0.74],
            roughness: 0.78,
            metallic: 0.0,
            sheen: 0.18,
            pattern: 0.0,
        },
        FabricKind::Denim => FabricMaterial {
            base_color: [0.20, 0.31, 0.50],
            roughness: 0.84,
            metallic: 0.0,
            sheen: 0.08,
            pattern: 1.0,
        },
        FabricKind::Silk => FabricMaterial {
            base_color: [0.78, 0.72, 0.80],
            roughness: 0.26,
            metallic: 0.0,
            sheen: 0.62,
            pattern: 0.0,
        },
        FabricKind::KnitJersey => FabricMaterial {
            base_color: [0.62, 0.64, 0.68],
            roughness: 0.88,
            metallic: 0.0,
            sheen: 0.14,
            pattern: 2.0,
        },
        FabricKind::Wool => FabricMaterial {
            base_color: [0.62, 0.50, 0.38],
            roughness: 0.93,
            metallic: 0.0,
            sheen: 0.22,
            pattern: 3.0,
        },
        FabricKind::Leather => FabricMaterial {
            base_color: [0.24, 0.16, 0.12],
            roughness: 0.40,
            metallic: 0.0,
            sheen: 0.05,
            pattern: 4.0,
        },
        FabricKind::Organza => FabricMaterial {
            base_color: [0.88, 0.86, 0.92],
            roughness: 0.34,
            metallic: 0.0,
            sheen: 0.68,
            pattern: 5.0,
        },
        FabricKind::Neoprene => FabricMaterial {
            base_color: [0.16, 0.17, 0.19],
            roughness: 0.90,
            metallic: 0.0,
            sheen: 0.04,
            pattern: 6.0,
        },
        FabricKind::Linen => FabricMaterial {
            base_color: [0.82, 0.76, 0.64],
            roughness: 0.86,
            metallic: 0.0,
            sheen: 0.10,
            pattern: 0.0,
        },
        FabricKind::Chiffon => FabricMaterial {
            base_color: [0.90, 0.86, 0.84],
            roughness: 0.42,
            metallic: 0.0,
            sheen: 0.52,
            pattern: 5.0,
        },
        FabricKind::Satin => FabricMaterial {
            base_color: [0.86, 0.76, 0.62],
            roughness: 0.22,
            metallic: 0.0,
            sheen: 0.78,
            pattern: 0.0,
        },
        FabricKind::Crepe => FabricMaterial {
            base_color: [0.36, 0.34, 0.36],
            roughness: 0.80,
            metallic: 0.0,
            sheen: 0.16,
            pattern: 6.0,
        },
        FabricKind::Flannel => FabricMaterial {
            base_color: [0.56, 0.18, 0.16],
            roughness: 0.94,
            metallic: 0.0,
            sheen: 0.20,
            pattern: 3.0,
        },
        FabricKind::Corduroy => FabricMaterial {
            base_color: [0.44, 0.30, 0.20],
            roughness: 0.92,
            metallic: 0.0,
            sheen: 0.26,
            pattern: 2.0,
        },
        FabricKind::Canvas => FabricMaterial {
            base_color: [0.68, 0.62, 0.46],
            roughness: 0.95,
            metallic: 0.0,
            sheen: 0.05,
            pattern: 0.0,
        },
        FabricKind::Tweed => FabricMaterial {
            base_color: [0.66, 0.60, 0.50],
            roughness: 0.95,
            metallic: 0.0,
            sheen: 0.18,
            pattern: 3.0,
        },
        FabricKind::Velvet => FabricMaterial {
            base_color: [0.32, 0.12, 0.30],
            roughness: 0.72,
            metallic: 0.0,
            sheen: 0.86,
            pattern: 0.0,
        },
        FabricKind::Nylon => FabricMaterial {
            base_color: [0.18, 0.20, 0.24],
            roughness: 0.38,
            metallic: 0.0,
            sheen: 0.44,
            pattern: 0.0,
        },
        FabricKind::Fleece => FabricMaterial {
            base_color: [0.72, 0.72, 0.70],
            roughness: 0.97,
            metallic: 0.0,
            sheen: 0.30,
            pattern: 3.0,
        },
        FabricKind::Tulle => FabricMaterial {
            base_color: [0.92, 0.90, 0.94],
            roughness: 0.50,
            metallic: 0.0,
            sheen: 0.60,
            pattern: 5.0,
        },
    }
}

/// Display settings for one render.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderSettings {
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Orbit camera.
    pub camera: Camera,
    /// Draw the avatar mannequin.
    pub show_avatar: bool,
    /// Draw the studio floor and grid.
    pub show_floor: bool,
    /// Avatar body size preset used when drawing the mannequin.
    pub body_size: BodySize,
    /// Avatar pose preset used when drawing the mannequin.
    pub body_pose: BodyPose,
    /// Optional custom avatar measurements overriding the size preset.
    pub avatar_measurements: Option<AvatarMeasurements>,
    /// Optional pose blend overriding the pose preset.
    pub pose_blend: Option<PoseBlend>,
    /// Imported triangle-mesh avatar drawn instead of the parametric mannequin.
    pub imported_avatar: Option<ImportedAvatar>,
    /// Fabric material override. `None` uses the simulation result's fabric.
    pub fabric: Option<FabricKind>,
    /// Per-piece fabric overrides. Empty uses the simulation result's overrides.
    pub piece_fabrics: BTreeMap<String, FabricKind>,
    /// Lighting preset.
    pub lighting: LightingPreset,
    /// Background style.
    pub background: BackgroundStyle,
    /// Floor style.
    pub floor_style: FloorStyle,
    /// Fit the camera to the garment bounds before rendering.
    pub fit_to_garment: bool,
    /// Selected piece index for highlight and readout.
    pub selected_piece: Option<usize>,
    /// Highlight the selected piece.
    pub show_selection: bool,
    /// Draw seam lines.
    pub show_seams: bool,
    /// Draw pin markers.
    pub show_pins: bool,
    /// Draw tack lines and markers.
    pub show_tacks: bool,
    /// Draw collision point markers.
    pub show_collision: bool,
    /// Draw cloth triangle wireframe.
    pub show_wireframe: bool,
    /// Draw the measurement readout.
    pub show_measurements: bool,
    /// Ground plane height in metres.
    pub ground_y_m: f32,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            width: 1400,
            height: 1400,
            camera: Camera::default(),
            show_avatar: true,
            show_floor: true,
            body_size: BodySize::Medium,
            body_pose: BodyPose::APose,
            avatar_measurements: None,
            pose_blend: None,
            imported_avatar: None,
            fabric: None,
            piece_fabrics: BTreeMap::new(),
            lighting: LightingPreset::StudioSoftbox,
            background: BackgroundStyle::Studio,
            floor_style: FloorStyle::Grid,
            fit_to_garment: false,
            selected_piece: None,
            show_selection: false,
            show_seams: false,
            show_pins: false,
            show_tacks: false,
            show_collision: false,
            show_wireframe: false,
            show_measurements: false,
            ground_y_m: 0.0,
        }
    }
}

/// Retopologised quad mesh drawn as an edge overlay in the 3D viewport.
pub struct RetopoOverlay<'a> {
    /// Retopo vertex positions in metres.
    pub positions_m: &'a [Vec3],
    /// Quad faces indexing `positions_m`.
    pub quads: &'a [[u32; 4]],
}

/// Cloth geometry to draw. Positions are in metres; triangles index into positions.
pub struct ClothFrame<'a> {
    /// Current particle positions in metres.
    pub positions: &'a [Vec3],
    /// Imported avatar vertices for this frame, when the frame shows an animated body.
    pub body_positions: Option<&'a [Vec3]>,
    /// Triangle vertex indices.
    pub triangles: &'a [[u32; 3]],
    /// Piece regions and names, used for grouping and fabric colour.
    pub pieces: &'a [ResultPieceRegion],
    /// Pattern-space positions in millimetres, used for procedural fabric coordinates.
    pub pattern_positions_mm: Option<&'a [Vec2]>,
    /// Seam particle chains for seam overlays.
    pub seam_lines: &'a [ResultSeamLine],
    /// Pinned particle indices for pin overlays.
    pub pinned_particles: &'a [usize],
    /// Resolved tacks for tack overlays.
    pub tacks: &'a [ResultTack],
    /// Resolved trims (buttons, zippers, piping) bound to the cloth.
    pub trims: &'a [ResultTrim],
    /// Resolved buttonholes bound to the cloth.
    pub buttonholes: &'a [muslin_core::ResultButtonhole],
    /// Optional retopologised quad wireframe overlay.
    pub retopo: Option<RetopoOverlay<'a>>,
}

/// A wgpu device, queue, and pipelines for rendering cloth plus the avatar mannequin.
pub struct ViewportRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_info: wgpu::AdapterInfo,
    mesh_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    floor_pipeline: wgpu::RenderPipeline,
    background_pipeline: wgpu::RenderPipeline,
    uniform_layout: wgpu::BindGroupLayout,
}

/// Create a headless wgpu device suitable for offscreen rendering.
///
/// Uses Vulkan, Metal, or DX12 (not OpenGL): the GL backend eagerly initialises EGL, which is
/// not available on a display-less server. Lavapipe (software Vulkan) works here.
pub fn create_headless_gpu() -> Result<(wgpu::Device, wgpu::Queue, wgpu::AdapterInfo), String> {
    pollster::block_on(create_headless_gpu_async())
}

async fn create_headless_gpu_async(
) -> Result<(wgpu::Device, wgpu::Queue, wgpu::AdapterInfo), String> {
    let backends = wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let mut adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        })
        .await
        .ok();
    if adapter.is_none() {
        adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
                apply_limit_buckets: false,
            })
            .await
            .ok();
    }
    let adapter = adapter.ok_or_else(|| "no graphics adapter available".to_owned())?;
    let adapter_info = adapter.get_info();
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("muslin-viewport-device"),
            required_features: wgpu::Features::empty(),
            required_limits: adapter.limits(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::default(),
            trace: wgpu::Trace::Off,
        })
        .await
        .map_err(|err| format!("could not create graphics device: {err}"))?;
    Ok((device, queue, adapter_info))
}

impl ViewportRenderer {
    /// Create a renderer on the default headless adapter.
    pub fn new() -> Result<Self, String> {
        let (device, queue, adapter_info) = create_headless_gpu()?;
        Ok(Self::with_device(device, queue, adapter_info))
    }

    /// Build the renderer on an existing device and queue.
    pub fn with_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        adapter_info: wgpu::AdapterInfo,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("muslin-viewport-shader"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(SHADER)),
        });
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("muslin-viewport-uniforms-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("muslin-viewport-pipeline-layout"),
            bind_group_layouts: &[Some(&uniform_layout)],
            immediate_size: 0,
        });

        let target_format = wgpu::TextureFormat::Rgba8Unorm;
        let depth_stencil = |write: bool, compare: wgpu::CompareFunction| {
            Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(write),
                depth_compare: Some(compare),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            })
        };

        let background_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("muslin-background-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_background"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_background"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: depth_stencil(false, wgpu::CompareFunction::Always),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let floor_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("muslin-floor-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_floor"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<FloorVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_floor"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: depth_stencil(true, wgpu::CompareFunction::Less),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let mesh_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("muslin-mesh-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_mesh"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<MeshVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x4, 4 => Float32x2
                    ],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_mesh"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: depth_stencil(true, wgpu::CompareFunction::Less),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let line_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("muslin-line-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_line"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<LineVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_line"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                // wgpu 30 rejects depth bias on non-triangle topology (the line pipeline).
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        Self {
            device,
            queue,
            adapter_info,
            mesh_pipeline,
            line_pipeline,
            floor_pipeline,
            background_pipeline,
            uniform_layout,
        }
    }

    /// Name and backend of the adapter in use, for diagnostics and honest reporting.
    pub fn adapter_description(&self) -> String {
        format!(
            "{} ({:?}, {:?})",
            self.adapter_info.name, self.adapter_info.backend, self.adapter_info.device_type
        )
    }

    /// Render one frame and return tightly packed RGBA8 pixels.
    pub fn render_rgba(
        &self,
        cloth: Option<&ClothFrame<'_>>,
        settings: &RenderSettings,
    ) -> Result<Vec<u8>, String> {
        if settings.width == 0 || settings.height == 0 {
            return Err("render width and height must be positive".to_owned());
        }
        if settings.width > 8192 || settings.height > 8192 {
            return Err("render width and height must be at most 8192".to_owned());
        }
        let width = settings.width;
        let height = settings.height;
        let camera = settings.camera.sanitized();

        let (vertices, indices) = build_scene_vertices(cloth, settings);
        let vertex_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("muslin-scene-vertices"),
            size: (vertices.len().max(1) * std::mem::size_of::<MeshVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !vertices.is_empty() {
            self.queue
                .write_buffer(&vertex_buffer, 0, bytemuck::cast_slice(&vertices));
        }
        let index_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("muslin-scene-indices"),
            size: (indices.len().max(1) * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !indices.is_empty() {
            self.queue
                .write_buffer(&index_buffer, 0, bytemuck::cast_slice(&indices));
        }

        let overlay_lines = build_overlay_lines(cloth, settings);
        let line_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("muslin-overlay-lines"),
            size: (overlay_lines.len().max(1) * std::mem::size_of::<LineVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !overlay_lines.is_empty() {
            self.queue
                .write_buffer(&line_buffer, 0, bytemuck::cast_slice(&overlay_lines));
        }

        let floor = if settings.show_floor && settings.floor_style != FloorStyle::None {
            let size = 8.0_f32;
            vec![
                FloorVertex {
                    position: [-size, settings.ground_y_m, -size],
                },
                FloorVertex {
                    position: [size, settings.ground_y_m, -size],
                },
                FloorVertex {
                    position: [size, settings.ground_y_m, size],
                },
                FloorVertex {
                    position: [-size, settings.ground_y_m, size],
                },
            ]
        } else {
            Vec::new()
        };
        let floor_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("muslin-floor-vertices"),
            size: (floor.len().max(1) * std::mem::size_of::<FloorVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !floor.is_empty() {
            self.queue
                .write_buffer(&floor_buffer, 0, bytemuck::cast_slice(&floor));
        }

        let aspect = width as f32 / height as f32;
        let view_proj = view_projection(&camera, aspect);
        let eye = camera.eye();
        let setup = lighting_setup(settings.lighting, settings.background);
        let globals = Globals {
            view_proj,
            camera_pos: [eye[0], eye[1], eye[2], 1.0],
            key_dir: normalize4(setup.key_dir),
            fill_dir: normalize4(setup.fill_dir),
            rim_dir: normalize4(setup.rim_dir),
            key_color: [
                setup.key_color[0],
                setup.key_color[1],
                setup.key_color[2],
                1.0,
            ],
            fill_color: [
                setup.fill_color[0],
                setup.fill_color[1],
                setup.fill_color[2],
                1.0,
            ],
            rim_color: [
                setup.rim_color[0],
                setup.rim_color[1],
                setup.rim_color[2],
                1.0,
            ],
            ambient_sky: [
                setup.ambient_sky[0],
                setup.ambient_sky[1],
                setup.ambient_sky[2],
                1.0,
            ],
            ambient_ground: [
                setup.ambient_ground[0],
                setup.ambient_ground[1],
                setup.ambient_ground[2],
                1.0,
            ],
            bg_top: [setup.bg_top[0], setup.bg_top[1], setup.bg_top[2], 1.0],
            bg_bottom: [
                setup.bg_bottom[0],
                setup.bg_bottom[1],
                setup.bg_bottom[2],
                1.0,
            ],
            bg_glow: [setup.bg_glow[0], setup.bg_glow[1], setup.bg_glow[2], 1.0],
            floor_base: [
                setup.floor_base[0],
                setup.floor_base[1],
                setup.floor_base[2],
                1.0,
            ],
            floor_line: [
                setup.floor_line[0],
                setup.floor_line[1],
                setup.floor_line[2],
                1.0,
            ],
            params: [
                width as f32,
                height as f32,
                background_code(settings.background),
                floor_code(settings.floor_style),
            ],
        };
        let uniform_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("muslin-viewport-uniforms"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&uniform_buffer, 0, bytemuck::bytes_of(&globals));
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("muslin-viewport-bind-group"),
            layout: &self.uniform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let color_texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("muslin-viewport-color"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_view = color_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("muslin-viewport-depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("muslin-viewport-encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("muslin-viewport-pass"),
                multiview_mask: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.043,
                            g: 0.043,
                            b: 0.047,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &bind_group, &[]);
            pass.set_pipeline(&self.background_pipeline);
            pass.draw(0..3, 0..1);
            if !floor.is_empty() {
                pass.set_pipeline(&self.floor_pipeline);
                pass.set_vertex_buffer(0, floor_buffer.slice(..));
                pass.draw(0..4, 0..1);
            }
            if !indices.is_empty() {
                pass.set_pipeline(&self.mesh_pipeline);
                pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
            }
            if !overlay_lines.is_empty() {
                pass.set_pipeline(&self.line_pipeline);
                pass.set_vertex_buffer(0, line_buffer.slice(..));
                pass.draw(0..overlay_lines.len() as u32, 0..1);
            }
        }

        let unpadded_bytes_per_row = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("muslin-viewport-readback"),
            size: padded_bytes_per_row as u64 * height as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &color_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv()
            .map_err(|err| format!("readback channel failed: {err}"))?
            .map_err(|err| format!("readback failed: {err}"))?;
        let mapped = slice
            .get_mapped_range()
            .map_err(|err| format!("readback map failed: {err}"))?;
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for row in 0..height as usize {
            let start = row * padded_bytes_per_row as usize;
            rgba.extend_from_slice(&mapped[start..start + unpadded_bytes_per_row as usize]);
        }
        drop(mapped);
        readback.unmap();
        Ok(rgba)
    }

    /// Render a simulation result (or one timeline frame) and return RGBA8 pixels.
    pub fn render_result_rgba(
        &self,
        result: &SimulationResult,
        positions: Option<&[Vec3]>,
        settings: &RenderSettings,
    ) -> Result<Vec<u8>, String> {
        let positions = positions.unwrap_or(&result.positions_m);
        let frame_body: Option<Vec<Vec3>> = result.avatar_mesh.as_ref().and_then(|mesh| {
            if !mesh.is_animated() {
                return None;
            }
            if let Some(frame) = result.frames.iter().find(|frame| {
                frame.positions_m.len() == positions.len()
                    && (frame.positions_m.as_ptr() == positions.as_ptr()
                        || frame.positions_m == positions)
            }) {
                frame.body_positions_m.clone()
            } else {
                let time = result
                    .frames
                    .last()
                    .map(|frame| frame.simulated_time_s)
                    .unwrap_or(result.config.dt_s * result.config.steps as f64);
                mesh.posed_vertices_at(time).ok()
            }
        });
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
            retopo: None,
        };
        let mut effective = settings.clone();
        if result.config.imported_avatar.is_some() {
            effective.imported_avatar = result.config.imported_avatar.clone();
        }
        effective.body_size = result.config.body_size;
        effective.body_pose = result.config.body_pose;
        effective.avatar_measurements = result.config.avatar_measurements;
        effective.pose_blend = result.config.pose_blend;
        effective.ground_y_m = result.config.ground_y_m as f32;
        if effective.fabric.is_none() {
            effective.fabric = Some(result.config.fabric);
        }
        if effective.piece_fabrics.is_empty() {
            effective.piece_fabrics = result.config.piece_fabrics.clone();
        }
        if effective.fit_to_garment {
            let (min, max) = bounds_of(positions);
            let aspect = effective.width as f32 / effective.height.max(1) as f32;
            effective.camera.fit_to_bounds(min, max, aspect);
        }
        let mut rgba = self.render_rgba(Some(&frame), &effective)?;
        if effective.show_measurements {
            draw_measurement_readout(
                &mut rgba,
                effective.width,
                effective.height,
                result,
                &effective,
            );
        }
        Ok(rgba)
    }

    /// Render a simulation result to a PNG file.
    pub fn render_result_to_png(
        &self,
        result: &SimulationResult,
        positions: Option<&[Vec3]>,
        settings: &RenderSettings,
        path: &Path,
    ) -> Result<u64, String> {
        let rgba = self.render_result_rgba(result, positions, settings)?;
        write_png(path, settings.width, settings.height, &rgba)
    }

    /// Render a turntable sequence around the garment and write numbered PNG frames.
    pub fn render_turntable_to_dir(
        &self,
        result: &SimulationResult,
        positions: Option<&[Vec3]>,
        settings: &RenderSettings,
        dir: &Path,
        frames: u32,
        prefix: &str,
    ) -> Result<Vec<(PathBuf, u64)>, String> {
        if frames == 0 || frames > 240 {
            return Err("turntable frames must be between 1 and 240".to_owned());
        }
        std::fs::create_dir_all(dir)
            .map_err(|err| format!("could not create {}: {err}", dir.display()))?;
        let prefix = if prefix.trim().is_empty() {
            "frame"
        } else {
            prefix.trim()
        };
        let mut written = Vec::with_capacity(frames as usize);
        for index in 0..frames {
            let mut frame_settings = settings.clone();
            frame_settings.camera = turntable_camera(settings.camera, index, frames);
            let path = dir.join(format!("{prefix}_{index:03}.png"));
            let bytes = self.render_result_to_png(result, positions, &frame_settings, &path)?;
            written.push((path, bytes));
        }
        Ok(written)
    }
}

/// Camera for one turntable frame: evenly spaced yaw around the garment.
pub fn turntable_camera(base: Camera, index: u32, frames: u32) -> Camera {
    let mut camera = base;
    let frames = frames.max(1);
    camera.yaw_deg = base.yaw_deg + 360.0 * index as f32 / frames as f32;
    camera
}

/// Convenience function: render a result with a fresh headless device and write a PNG.
pub fn render_result_png(
    result: &SimulationResult,
    positions: Option<&[Vec3]>,
    settings: &RenderSettings,
    path: &Path,
) -> Result<u64, String> {
    let renderer = ViewportRenderer::new()?;
    renderer.render_result_to_png(result, positions, settings, path)
}

/// Write tightly packed RGBA8 pixels as a PNG file, creating parent directories.
pub fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<u64, String> {
    let expected = width as usize * height as usize * 4;
    if rgba.len() != expected {
        return Err(format!(
            "pixel buffer has {} bytes; expected {expected}",
            rgba.len()
        ));
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("could not create {}: {err}", parent.display()))?;
        }
    }
    let file = std::fs::File::create(path)
        .map_err(|err| format!("could not create {}: {err}", path.display()))?;
    let writer = std::io::BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|err| format!("PNG header failed: {err}"))?;
    writer
        .write_image_data(rgba)
        .map_err(|err| format!("PNG write failed: {err}"))?;
    writer
        .finish()
        .map_err(|err| format!("PNG finish failed: {err}"))?;
    Ok(rgba.len() as u64)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    key_dir: [f32; 4],
    fill_dir: [f32; 4],
    rim_dir: [f32; 4],
    key_color: [f32; 4],
    fill_color: [f32; 4],
    rim_color: [f32; 4],
    ambient_sky: [f32; 4],
    ambient_ground: [f32; 4],
    bg_top: [f32; 4],
    bg_bottom: [f32; 4],
    bg_glow: [f32; 4],
    floor_base: [f32; 4],
    floor_line: [f32; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MeshVertex {
    position: [f32; 3],
    normal: [f32; 3],
    color: [f32; 4],
    material: [f32; 4],
    uv: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LineVertex {
    position: [f32; 3],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FloorVertex {
    position: [f32; 3],
}

struct LightingSetup {
    key_dir: [f32; 4],
    fill_dir: [f32; 4],
    rim_dir: [f32; 4],
    key_color: [f32; 3],
    fill_color: [f32; 3],
    rim_color: [f32; 3],
    ambient_sky: [f32; 3],
    ambient_ground: [f32; 3],
    bg_top: [f32; 3],
    bg_bottom: [f32; 3],
    bg_glow: [f32; 3],
    floor_base: [f32; 3],
    floor_line: [f32; 3],
}

fn background_code(style: BackgroundStyle) -> f32 {
    match style {
        BackgroundStyle::Studio => 0.0,
        BackgroundStyle::Neutral => 1.0,
        BackgroundStyle::Clean => 2.0,
    }
}

fn floor_code(style: FloorStyle) -> f32 {
    match style {
        FloorStyle::Grid => 0.0,
        FloorStyle::Plain => 1.0,
        FloorStyle::None => 2.0,
    }
}

fn lighting_setup(lighting: LightingPreset, background: BackgroundStyle) -> LightingSetup {
    let mut setup = match lighting {
        LightingPreset::StudioSoftbox => LightingSetup {
            key_dir: [0.35, 0.78, 0.52, 0.0],
            fill_dir: [-0.65, 0.25, 0.35, 0.0],
            rim_dir: [-0.35, 0.35, -0.85, 0.0],
            key_color: [1.05 * 3.3, 0.98 * 3.3, 0.90 * 3.3],
            fill_color: [0.72 * 0.95, 0.82 * 0.95, 1.0 * 0.95],
            rim_color: [0.95 * 1.45, 0.90 * 1.45, 0.82 * 1.45],
            ambient_sky: [0.055, 0.060, 0.070],
            ambient_ground: [0.13, 0.14, 0.16],
            bg_top: [0.045, 0.046, 0.050],
            bg_bottom: [0.075, 0.077, 0.083],
            bg_glow: [0.045, 0.044, 0.042],
            floor_base: [0.052, 0.054, 0.060],
            floor_line: [0.16, 0.165, 0.18],
        },
        LightingPreset::Dusk => LightingSetup {
            key_dir: [-0.55, 0.35, 0.75, 0.0],
            fill_dir: [0.65, 0.20, 0.40, 0.0],
            rim_dir: [-0.20, 0.50, -0.80, 0.0],
            key_color: [1.0 * 2.4, 0.55 * 2.4, 0.28 * 2.4],
            fill_color: [0.35 * 0.8, 0.42 * 0.8, 0.85 * 0.8],
            rim_color: [0.90 * 1.1, 0.45 * 1.1, 0.35 * 1.1],
            ambient_sky: [0.045, 0.040, 0.075],
            ambient_ground: [0.11, 0.075, 0.09],
            bg_top: [0.035, 0.028, 0.055],
            bg_bottom: [0.10, 0.055, 0.065],
            bg_glow: [0.10, 0.055, 0.035],
            floor_base: [0.045, 0.038, 0.050],
            floor_line: [0.14, 0.10, 0.12],
        },
        LightingPreset::Neutral => LightingSetup {
            key_dir: [0.30, 0.80, 0.50, 0.0],
            fill_dir: [-0.60, 0.30, 0.40, 0.0],
            rim_dir: [-0.30, 0.40, -0.85, 0.0],
            key_color: [1.0 * 2.6, 1.0 * 2.6, 1.0 * 2.6],
            fill_color: [0.95, 0.97, 1.0],
            rim_color: [0.90, 0.90, 0.90],
            ambient_sky: [0.16, 0.16, 0.17],
            ambient_ground: [0.22, 0.22, 0.23],
            bg_top: [0.16, 0.165, 0.175],
            bg_bottom: [0.22, 0.225, 0.235],
            bg_glow: [0.02, 0.02, 0.02],
            floor_base: [0.14, 0.145, 0.155],
            floor_line: [0.30, 0.305, 0.32],
        },
    };
    match background {
        BackgroundStyle::Studio => {}
        BackgroundStyle::Neutral => {
            setup.bg_top = [0.20, 0.205, 0.215];
            setup.bg_bottom = [0.27, 0.275, 0.285];
            setup.bg_glow = [0.02, 0.02, 0.02];
            setup.floor_base = [0.18, 0.185, 0.195];
            setup.floor_line = [0.34, 0.345, 0.36];
        }
        BackgroundStyle::Clean => {
            setup.bg_top = [0.86, 0.86, 0.84];
            setup.bg_bottom = [0.78, 0.78, 0.76];
            setup.bg_glow = [0.0, 0.0, 0.0];
            setup.floor_base = [0.74, 0.74, 0.72];
            setup.floor_line = [0.82, 0.82, 0.80];
        }
    }
    setup
}

fn bounds_of(positions: &[Vec3]) -> ([f32; 3], [f32; 3]) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for p in positions {
        let v = [p.x as f32, p.y as f32, p.z as f32];
        for axis in 0..3 {
            min[axis] = min[axis].min(v[axis]);
            max[axis] = max[axis].max(v[axis]);
        }
    }
    if !min[0].is_finite() || !max[0].is_finite() {
        return ([-0.5, 0.0, -0.5], [0.5, 1.8, 0.5]);
    }
    (min, max)
}

fn build_scene_vertices(
    cloth: Option<&ClothFrame<'_>>,
    settings: &RenderSettings,
) -> (Vec<MeshVertex>, Vec<u32>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    if settings.show_avatar {
        let color = srgb_to_linear([0.72, 0.70, 0.67]);
        if let Some(imported) = &settings.imported_avatar {
            let body = cloth
                .and_then(|frame| frame.body_positions)
                .unwrap_or(&imported.vertices_m);
            let mut normals = vec![Vec3::zero(); body.len()];
            for triangle in &imported.triangles {
                let [a, b, c] = *triangle as [u32; 3];
                let (a, b, c) = (a as usize, b as usize, c as usize);
                if a >= body.len() || b >= body.len() || c >= body.len() {
                    continue;
                }
                let normal = (body[b] - body[a]).cross(body[c] - body[a]);
                normals[a] += normal;
                normals[b] += normal;
                normals[c] += normal;
            }
            let offset = vertices.len() as u32;
            for (index, position) in body.iter().enumerate() {
                let normal = if normals[index].length_sq() > 1e-18 {
                    normals[index].normalize_or_zero()
                } else {
                    Vec3::up()
                };
                vertices.push(MeshVertex {
                    position: [position.x as f32, position.y as f32, position.z as f32],
                    normal: [normal.x as f32, normal.y as f32, normal.z as f32],
                    color: [color[0], color[1], color[2], 0.0],
                    material: [0.56, 0.0, 0.0, 0.0],
                    uv: [position.x as f32, position.y as f32],
                });
            }
            for triangle in &imported.triangles {
                let [a, b, c] = *triangle as [u32; 3];
                let (a, b, c) = (a as usize, b as usize, c as usize);
                if a < body.len() && b < body.len() && c < body.len() {
                    indices.push(offset + a as u32);
                    indices.push(offset + b as u32);
                    indices.push(offset + c as u32);
                }
            }
        }
        for part in if settings.imported_avatar.is_some() {
            Vec::new()
        } else {
            mannequin_custom(
                settings.body_size,
                settings.body_pose,
                settings.avatar_measurements,
                settings.pose_blend,
            )
        } {
            let (mut part_vertices, mut part_indices) = match part {
                BodyPrimitive::Ellipsoid { center, radii } => ellipsoid_mesh(
                    [center.x as f32, center.y as f32, center.z as f32],
                    [radii.x as f32, radii.y as f32, radii.z as f32],
                    color,
                    0.56,
                    0.0,
                ),
                BodyPrimitive::Capsule { a, b, radius } => capsule_mesh(
                    [a.x as f32, a.y as f32, a.z as f32],
                    [b.x as f32, b.y as f32, b.z as f32],
                    radius as f32,
                    color,
                    0.56,
                    0.0,
                ),
            };
            let offset = vertices.len() as u32;
            for index in &mut part_indices {
                *index += offset;
            }
            vertices.append(&mut part_vertices);
            indices.append(&mut part_indices);
        }
    }
    if let Some(cloth) = cloth {
        let position_count = cloth.positions.len();
        let mut normals = vec![Vec3::zero(); position_count];
        for triangle in cloth.triangles {
            let a = triangle[0] as usize;
            let b = triangle[1] as usize;
            let c = triangle[2] as usize;
            if a >= position_count || b >= position_count || c >= position_count {
                continue;
            }
            let pa = cloth.positions[a];
            let pb = cloth.positions[b];
            let pc = cloth.positions[c];
            let normal = (pb - pa).cross(pc - pa);
            normals[a] += normal;
            normals[b] += normal;
            normals[c] += normal;
        }
        let fallback_fabric = settings.fabric.unwrap_or(FabricKind::CottonPoplin);
        let offset = vertices.len() as u32;
        for (index, position) in cloth.positions.iter().enumerate() {
            let piece_index = cloth
                .pieces
                .iter()
                .position(|piece| {
                    index >= piece.particle_range[0] && index < piece.particle_range[1]
                })
                .unwrap_or(0);
            let piece_id = cloth.pieces.get(piece_index).map(|piece| piece.id.as_str());
            let fabric = piece_id
                .and_then(|id| settings.piece_fabrics.get(id).copied())
                .unwrap_or(fallback_fabric);
            let material = fabric_material(fabric);
            let base = srgb_to_linear(material.base_color);
            let normal = if normals[index].length_sq() > 1e-18 {
                normals[index].normalize_or_zero()
            } else {
                Vec3::up()
            };
            let uv = cloth
                .pattern_positions_mm
                .and_then(|positions| positions.get(index))
                .map(|p| [p.x as f32, p.y as f32])
                .unwrap_or([position.x as f32 * 1000.0, position.z as f32 * 1000.0]);
            let highlight =
                if settings.show_selection && settings.selected_piece == Some(piece_index) {
                    1.0
                } else {
                    0.0
                };
            vertices.push(MeshVertex {
                position: [position.x as f32, position.y as f32, position.z as f32],
                normal: [normal.x as f32, normal.y as f32, normal.z as f32],
                color: [base[0], base[1], base[2], highlight],
                material: [
                    material.roughness,
                    material.metallic,
                    material.sheen,
                    material.pattern,
                ],
                uv,
            });
        }
        for triangle in cloth.triangles {
            let a = triangle[0] as usize;
            let b = triangle[1] as usize;
            let c = triangle[2] as usize;
            if a < position_count && b < position_count && c < position_count {
                indices.push(offset + triangle[0]);
                indices.push(offset + triangle[1]);
                indices.push(offset + triangle[2]);
            }
        }
        // Trims follow the cloth: evaluate each trim mesh at the current particle positions.
        for trim in cloth.trims {
            let trim_positions = trim.evaluated_vertices(cloth.positions, cloth.triangles);
            if trim_positions.is_empty() || trim.triangles.is_empty() {
                continue;
            }
            let mut trim_normals = vec![Vec3::zero(); trim_positions.len()];
            for triangle in trim.triangles.iter().chain(&trim.thread_triangles) {
                let (a, b, c) = (
                    triangle[0] as usize,
                    triangle[1] as usize,
                    triangle[2] as usize,
                );
                if a >= trim_positions.len()
                    || b >= trim_positions.len()
                    || c >= trim_positions.len()
                {
                    continue;
                }
                let normal = (trim_positions[b] - trim_positions[a])
                    .cross(trim_positions[c] - trim_positions[a]);
                trim_normals[a] += normal;
                trim_normals[b] += normal;
                trim_normals[c] += normal;
            }
            let trim_material = fabric_material(trim.material);
            let body_color = srgb_to_linear(trim_material.base_color);
            let thread_color = srgb_to_linear([0.88, 0.86, 0.78]);
            let trim_offset = vertices.len() as u32;
            for (index, position) in trim_positions.iter().enumerate() {
                let unit = trim_normals[index].normalize_or_zero();
                let unit = if unit.length_sq() > 0.5 {
                    unit
                } else {
                    Vec3::up()
                };
                vertices.push(MeshVertex {
                    position: [position.x as f32, position.y as f32, position.z as f32],
                    normal: [unit.x as f32, unit.y as f32, unit.z as f32],
                    color: [body_color[0], body_color[1], body_color[2], 0.0],
                    material: [
                        trim_material.roughness,
                        trim_material.metallic,
                        trim_material.sheen,
                        trim_material.pattern,
                    ],
                    uv: [position.x as f32, position.y as f32],
                });
            }
            for triangle in &trim.triangles {
                indices.push(trim_offset + triangle[0]);
                indices.push(trim_offset + triangle[1]);
                indices.push(trim_offset + triangle[2]);
            }
            if !trim.thread_triangles.is_empty() {
                let thread_offset = vertices.len() as u32;
                for (index, position) in trim_positions.iter().enumerate() {
                    let unit = trim_normals[index].normalize_or_zero();
                    let unit = if unit.length_sq() > 0.5 {
                        unit
                    } else {
                        Vec3::up()
                    };
                    vertices.push(MeshVertex {
                        position: [position.x as f32, position.y as f32, position.z as f32],
                        normal: [unit.x as f32, unit.y as f32, unit.z as f32],
                        color: [thread_color[0], thread_color[1], thread_color[2], 0.0],
                        material: [0.55, 0.15, 0.3, 0.0],
                        uv: [position.x as f32, position.y as f32],
                    });
                }
                for triangle in &trim.thread_triangles {
                    indices.push(thread_offset + triangle[0]);
                    indices.push(thread_offset + triangle[1]);
                    indices.push(thread_offset + triangle[2]);
                }
            }
        }
        // Buttonholes follow the cloth as stitched frames in the thread colour.
        for hole in cloth.buttonholes {
            let hole_positions = hole.evaluated_vertices(cloth.positions, cloth.triangles);
            if hole_positions.is_empty() || hole.triangles.is_empty() {
                continue;
            }
            let mut hole_normals = vec![Vec3::zero(); hole_positions.len()];
            for triangle in &hole.triangles {
                let (a, b, c) = (
                    triangle[0] as usize,
                    triangle[1] as usize,
                    triangle[2] as usize,
                );
                if a >= hole_positions.len()
                    || b >= hole_positions.len()
                    || c >= hole_positions.len()
                {
                    continue;
                }
                let normal = (hole_positions[b] - hole_positions[a])
                    .cross(hole_positions[c] - hole_positions[a]);
                hole_normals[a] += normal;
                hole_normals[b] += normal;
                hole_normals[c] += normal;
            }
            let hole_color = srgb_to_linear([0.88, 0.86, 0.78]);
            let hole_offset = vertices.len() as u32;
            for (index, position) in hole_positions.iter().enumerate() {
                let unit = hole_normals[index].normalize_or_zero();
                let unit = if unit.length_sq() > 0.5 {
                    unit
                } else {
                    Vec3::up()
                };
                vertices.push(MeshVertex {
                    position: [position.x as f32, position.y as f32, position.z as f32],
                    normal: [unit.x as f32, unit.y as f32, unit.z as f32],
                    color: [hole_color[0], hole_color[1], hole_color[2], 0.0],
                    material: [0.55, 0.15, 0.3, 0.0],
                    uv: [position.x as f32, position.y as f32],
                });
            }
            for triangle in &hole.triangles {
                indices.push(hole_offset + triangle[0]);
                indices.push(hole_offset + triangle[1]);
                indices.push(hole_offset + triangle[2]);
            }
        }
    }
    (vertices, indices)
}

fn build_overlay_lines(
    cloth: Option<&ClothFrame<'_>>,
    settings: &RenderSettings,
) -> Vec<LineVertex> {
    let Some(cloth) = cloth else {
        return Vec::new();
    };
    let positions = cloth.positions;
    let mut lines = Vec::new();
    let push_segment = |lines: &mut Vec<LineVertex>, a: Vec3, b: Vec3, color: [f32; 4]| {
        lines.push(LineVertex {
            position: [a.x as f32, a.y as f32, a.z as f32],
            color,
        });
        lines.push(LineVertex {
            position: [b.x as f32, b.y as f32, b.z as f32],
            color,
        });
    };
    let push_cross = |lines: &mut Vec<LineVertex>, p: Vec3, size: f64, color: [f32; 4]| {
        let axes = [
            Vec3::new(size, 0.0, 0.0),
            Vec3::new(0.0, size, 0.0),
            Vec3::new(0.0, 0.0, size),
        ];
        for axis in axes {
            push_segment(lines, p - axis, p + axis, color);
        }
    };
    let valid = |index: usize| index < positions.len();
    if let Some(ref retopo) = cloth.retopo {
        // Quad-dominant retopology overlay: each quad edge is drawn in bright cyan so the
        // retopo mesh and its target edge length are readable over the simulated cloth.
        let color = [0.20, 0.95, 1.0, 1.0];
        let rp = retopo.positions_m;
        let rvalid = |index: usize| index < rp.len();
        for quad in retopo.quads {
            for k in 0..4 {
                let a = quad[k] as usize;
                let b = quad[(k + 1) % 4] as usize;
                if rvalid(a) && rvalid(b) {
                    push_segment(&mut lines, rp[a], rp[b], color);
                }
            }
        }
    }
    if settings.show_wireframe {
        let color = [0.72, 0.78, 0.86, 0.55];
        for triangle in cloth.triangles {
            let [a, b, c] = [
                triangle[0] as usize,
                triangle[1] as usize,
                triangle[2] as usize,
            ];
            if valid(a) && valid(b) && valid(c) {
                push_segment(&mut lines, positions[a], positions[b], color);
                push_segment(&mut lines, positions[b], positions[c], color);
                push_segment(&mut lines, positions[c], positions[a], color);
            }
        }
    }
    if settings.show_selection {
        if let Some(selected) = settings.selected_piece {
            if let Some(piece) = cloth.pieces.get(selected) {
                let color = [1.0, 0.72, 0.30, 0.95];
                let start = piece.triangle_range[0];
                let end = piece.triangle_range[1].min(cloth.triangles.len());
                for triangle in &cloth.triangles[start..end] {
                    let [a, b, c] = [
                        triangle[0] as usize,
                        triangle[1] as usize,
                        triangle[2] as usize,
                    ];
                    if valid(a) && valid(b) && valid(c) {
                        push_segment(&mut lines, positions[a], positions[b], color);
                        push_segment(&mut lines, positions[b], positions[c], color);
                        push_segment(&mut lines, positions[c], positions[a], color);
                    }
                }
            }
        }
    }
    if settings.show_seams {
        let color = [0.25, 0.85, 1.0, 0.95];
        for seam in cloth.seam_lines {
            for pair in seam.particles.windows(2) {
                if valid(pair[0]) && valid(pair[1]) {
                    push_segment(&mut lines, positions[pair[0]], positions[pair[1]], color);
                }
            }
        }
    }
    if settings.show_pins {
        let color = [0.35, 1.0, 0.55, 0.95];
        for &index in cloth.pinned_particles {
            if valid(index) {
                push_cross(&mut lines, positions[index], 0.018, color);
            }
        }
    }
    if settings.show_tacks {
        let color = [1.0, 0.55, 0.20, 0.95];
        for tack in cloth.tacks {
            if !valid(tack.a) {
                continue;
            }
            let target = match tack.target {
                ResultTackTarget::Point { b } => {
                    if valid(b) {
                        Some(positions[b])
                    } else {
                        None
                    }
                }
                ResultTackTarget::Line { start, end } => {
                    if valid(start) && valid(end) {
                        Some((positions[start] + positions[end]) * 0.5)
                    } else {
                        None
                    }
                }
            };
            if let Some(target) = target {
                push_segment(&mut lines, positions[tack.a], target, color);
                push_cross(&mut lines, positions[tack.a], 0.014, color);
                push_cross(&mut lines, target, 0.014, color);
            }
        }
    }
    if settings.show_collision {
        let color = [1.0, 0.25, 0.45, 0.95];
        let mut count = 0usize;
        for p in positions {
            if count >= 600 {
                break;
            }
            if is_collision_point(*p, settings) {
                push_cross(&mut lines, *p, 0.012, color);
                count += 1;
            }
        }
    }
    lines
}

fn is_collision_point(p: Vec3, settings: &RenderSettings) -> bool {
    if p.y <= settings.ground_y_m as f64 + 0.003 {
        return true;
    }
    let primitives = mannequin_custom(
        settings.body_size,
        settings.body_pose,
        settings.avatar_measurements,
        settings.pose_blend,
    );
    let threshold = 0.008_f64;
    for primitive in primitives {
        match primitive {
            BodyPrimitive::Ellipsoid { center, radii } => {
                let dx = (p.x - center.x) / radii.x.max(1e-6);
                let dy = (p.y - center.y) / radii.y.max(1e-6);
                let dz = (p.z - center.z) / radii.z.max(1e-6);
                let norm = (dx * dx + dy * dy + dz * dz).sqrt();
                let min_radius = radii.x.min(radii.y).min(radii.z).max(1e-6);
                if ((norm - 1.0).abs() * min_radius) <= threshold {
                    return true;
                }
            }
            BodyPrimitive::Capsule { a, b, radius } => {
                let ab = b - a;
                let denom = ab.length_sq();
                let t = if denom > 1e-12 {
                    ((p - a).dot(ab) / denom).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let closest = a + ab * t;
                if ((p - closest).length() - radius).abs() <= threshold {
                    return true;
                }
            }
        }
    }
    false
}

fn push_vertex(
    vertices: &mut Vec<MeshVertex>,
    position: [f32; 3],
    normal: [f32; 3],
    color: [f32; 3],
    roughness: f32,
    metallic: f32,
) -> u32 {
    let index = vertices.len() as u32;
    vertices.push(MeshVertex {
        position,
        normal,
        color: [color[0], color[1], color[2], 0.0],
        material: [roughness, metallic, 0.0, 0.0],
        uv: [0.0, 0.0],
    });
    index
}

fn ellipsoid_mesh(
    center: [f32; 3],
    radii: [f32; 3],
    color: [f32; 3],
    roughness: f32,
    metallic: f32,
) -> (Vec<MeshVertex>, Vec<u32>) {
    let rings = 18usize;
    let segments = 28usize;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for ring in 0..=rings {
        let theta = std::f32::consts::PI * ring as f32 / rings as f32;
        let sin_t = theta.sin();
        let cos_t = theta.cos();
        for segment in 0..=segments {
            let phi = std::f32::consts::TAU * segment as f32 / segments as f32;
            let unit = [sin_t * phi.cos(), cos_t, sin_t * phi.sin()];
            let position = [
                center[0] + unit[0] * radii[0],
                center[1] + unit[1] * radii[1],
                center[2] + unit[2] * radii[2],
            ];
            let normal = normalize3([unit[0] / radii[0], unit[1] / radii[1], unit[2] / radii[2]]);
            push_vertex(&mut vertices, position, normal, color, roughness, metallic);
        }
    }
    let stride = segments + 1;
    for ring in 0..rings {
        for segment in 0..segments {
            let a = (ring * stride + segment) as u32;
            let b = ((ring + 1) * stride + segment) as u32;
            let c = ((ring + 1) * stride + segment + 1) as u32;
            let d = (ring * stride + segment + 1) as u32;
            indices.extend_from_slice(&[a, b, d, d, b, c]);
        }
    }
    (vertices, indices)
}

fn capsule_mesh(
    a: [f32; 3],
    b: [f32; 3],
    radius: f32,
    color: [f32; 3],
    roughness: f32,
    metallic: f32,
) -> (Vec<MeshVertex>, Vec<u32>) {
    let d = normalize3([b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
    let helper = if d[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let u = normalize3(cross3([d[0], d[1], d[2]], helper));
    let v = normalize3(cross3([d[0], d[1], d[2]], [u[0], u[1], u[2]]));
    let mid = [
        (a[0] + b[0]) * 0.5,
        (a[1] + b[1]) * 0.5,
        (a[2] + b[2]) * 0.5,
    ];
    let half = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt() * 0.5;
    let cap_rings = 7usize;
    let segments = 22usize;
    let mut ring_defs: Vec<(f32, f32, f32)> = Vec::new();
    for ring in 0..=cap_rings {
        let angle = -std::f32::consts::FRAC_PI_2
            + std::f32::consts::FRAC_PI_2 * ring as f32 / cap_rings as f32;
        ring_defs.push((
            -half + radius * angle.sin(),
            radius * angle.cos(),
            angle.sin(),
        ));
    }
    for ring in 0..=cap_rings {
        let angle = std::f32::consts::FRAC_PI_2 * ring as f32 / cap_rings as f32;
        ring_defs.push((
            half + radius * angle.sin(),
            radius * angle.cos(),
            angle.sin(),
        ));
    }
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for (axial, radial, normal_axial) in &ring_defs {
        for segment in 0..=segments {
            let phi = std::f32::consts::TAU * segment as f32 / segments as f32;
            let (sin_p, cos_p) = phi.sin_cos();
            let dir = [
                u[0] * cos_p + v[0] * sin_p,
                u[1] * cos_p + v[1] * sin_p,
                u[2] * cos_p + v[2] * sin_p,
            ];
            let normal_scale = (radial / radius.max(1e-6)).clamp(0.0, 1.0);
            let normal = [
                dir[0] * normal_scale + d[0] * normal_axial,
                dir[1] * normal_scale + d[1] * normal_axial,
                dir[2] * normal_scale + d[2] * normal_axial,
            ];
            let position = [
                mid[0] + d[0] * axial + dir[0] * radial,
                mid[1] + d[1] * axial + dir[1] * radial,
                mid[2] + d[2] * axial + dir[2] * radial,
            ];
            push_vertex(
                &mut vertices,
                position,
                normalize3(normal),
                color,
                roughness,
                metallic,
            );
        }
    }
    let stride = segments + 1;
    for ring in 0..ring_defs.len() - 1 {
        for segment in 0..segments {
            let a = (ring * stride + segment) as u32;
            let b = ((ring + 1) * stride + segment) as u32;
            let c = ((ring + 1) * stride + segment + 1) as u32;
            let e = (ring * stride + segment + 1) as u32;
            indices.extend_from_slice(&[a, b, e, e, b, c]);
        }
    }
    (vertices, indices)
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-12 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn normalize4(v: [f32; 4]) -> [f32; 4] {
    let n = normalize3([v[0], v[1], v[2]]);
    [n[0], n[1], n[2], 0.0]
}

fn srgb_to_linear(c: [f32; 3]) -> [f32; 3] {
    let f = |x: f32| {
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    [f(c[0]), f(c[1]), f(c[2])]
}

fn perspective_rh_zo(fov_y: f32, aspect: f32, near: f32, far: f32) -> [[f32; 4]; 4] {
    let f = 1.0 / (fov_y * 0.5).tan();
    [
        [f / aspect, 0.0, 0.0, 0.0],
        [0.0, f, 0.0, 0.0],
        [0.0, 0.0, far / (near - far), -1.0],
        [0.0, 0.0, (near * far) / (near - far), 0.0],
    ]
}

fn orthographic_rh_zo(half_height: f32, aspect: f32, near: f32, far: f32) -> [[f32; 4]; 4] {
    let half_width = half_height * aspect.max(0.01);
    [
        [1.0 / half_width, 0.0, 0.0, 0.0],
        [0.0, 1.0 / half_height, 0.0, 0.0],
        [0.0, 0.0, 1.0 / (near - far), 0.0],
        [0.0, 0.0, near / (near - far), 1.0],
    ]
}

fn look_at_rh(eye: [f32; 3], target: [f32; 3], up: [f32; 3]) -> [[f32; 4]; 4] {
    let z = normalize_vec3([eye[0] - target[0], eye[1] - target[1], eye[2] - target[2]]);
    let x = normalize_vec3(cross_vec3(up, z));
    let y = cross_vec3(z, x);
    [
        [x[0], y[0], z[0], 0.0],
        [x[1], y[1], z[1], 0.0],
        [x[2], y[2], z[2], 0.0],
        [
            -(x[0] * eye[0] + x[1] * eye[1] + x[2] * eye[2]),
            -(y[0] * eye[0] + y[1] * eye[1] + y[2] * eye[2]),
            -(z[0] * eye[0] + z[1] * eye[1] + z[2] * eye[2]),
            1.0,
        ],
    ]
}

fn normalize_vec3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-12 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn cross_vec3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn mul_mat4(a: [[f32; 4]; 4], b: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0f32; 4]; 4];
    for col in 0..4 {
        for row in 0..4 {
            out[col][row] = a[0][row] * b[col][0]
                + a[1][row] * b[col][1]
                + a[2][row] * b[col][2]
                + a[3][row] * b[col][3];
        }
    }
    out
}

fn view_projection(camera: &Camera, aspect: f32) -> [[f32; 4]; 4] {
    let eye = camera.eye();
    let view = look_at_rh(eye, camera.target_m, [0.0, 1.0, 0.0]);
    let proj = if camera.orthographic {
        let half_height = camera.distance_m * (camera.fov_deg.to_radians() * 0.5).tan();
        orthographic_rh_zo(half_height.max(0.05), aspect, 0.05, 80.0)
    } else {
        perspective_rh_zo(camera.fov_deg.to_radians(), aspect, 0.05, 60.0)
    };
    mul_mat4(proj, view)
}

/// Project a world point in metres to pixel coordinates inside a viewport of `width` x
/// `height` using the same camera matrix as the viewport renderer. Returns `None` when the
/// point is behind the camera or the projection is not finite.
pub fn project_to_viewport(
    camera: &Camera,
    width: f32,
    height: f32,
    point: [f32; 3],
) -> Option<[f32; 2]> {
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let m = view_projection(camera, width / height);
    let x = m[0][0] * point[0] + m[1][0] * point[1] + m[2][0] * point[2] + m[3][0];
    let y = m[0][1] * point[0] + m[1][1] * point[1] + m[2][1] * point[2] + m[3][1];
    let w = m[0][3] * point[0] + m[1][3] * point[1] + m[2][3] * point[2] + m[3][3];
    if !x.is_finite() || !y.is_finite() || w <= 1e-6 {
        return None;
    }
    let ndc_x = x / w;
    let ndc_y = y / w;
    Some([
        (ndc_x * 0.5 + 0.5) * width,
        (1.0 - (ndc_y * 0.5 + 0.5)) * height,
    ])
}

// ---------------------------------------------------------------------------
// Measurement readout: a small built-in 5x7 bitmap font drawn into the RGBA buffer.
// ---------------------------------------------------------------------------

fn draw_measurement_readout(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    result: &SimulationResult,
    settings: &RenderSettings,
) {
    let s = &result.summary;
    let fabric = settings
        .fabric
        .unwrap_or(result.config.fabric)
        .label()
        .to_uppercase();
    let mut lines = vec![
        format!("MUSLIN STUDIO  {fabric}"),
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
    if let Some(index) = settings.selected_piece {
        if let Some(piece) = result.pieces.get(index) {
            lines.push(format!("SELECTED {}", piece.id.to_uppercase()));
        }
    }
    let scale = if width >= 1000 { 2u32 } else { 1u32 };
    let pad = 8u32 * scale;
    let line_height = 10u32 * scale;
    let max_chars = lines.iter().map(|line| line.len()).max().unwrap_or(0) as u32;
    let panel_w = (max_chars * 6 * scale + pad * 2).min(width);
    let panel_h = (lines.len() as u32 * line_height + pad * 2).min(height);
    let x0 = 12u32.min(width.saturating_sub(panel_w));
    let y0 = height.saturating_sub(panel_h + 12);
    for y in y0..(y0 + panel_h).min(height) {
        for x in x0..(x0 + panel_w).min(width) {
            blend_pixel(rgba, width, height, x, y, [0.04, 0.045, 0.055, 0.78]);
        }
    }
    for (line_index, line) in lines.iter().enumerate() {
        let mut cursor_x = x0 + pad;
        let cursor_y = y0 + pad + line_index as u32 * line_height;
        for ch in line.chars() {
            draw_glyph(
                rgba,
                width,
                height,
                (cursor_x, cursor_y),
                ch,
                scale,
                [0.92, 0.90, 0.84, 1.0],
            );
            cursor_x += 6 * scale;
        }
    }
}

fn blend_pixel(rgba: &mut [u8], width: u32, height: u32, x: u32, y: u32, color: [f32; 4]) {
    if x >= width || y >= height {
        return;
    }
    let index = ((y * width + x) * 4) as usize;
    let alpha = color[3].clamp(0.0, 1.0);
    for channel in 0..3 {
        let src = color[channel].clamp(0.0, 1.0) * 255.0;
        let dst = rgba[index + channel] as f32;
        rgba[index + channel] = (src * alpha + dst * (1.0 - alpha)).round() as u8;
    }
    rgba[index + 3] = 255;
}

fn draw_glyph(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    origin: (u32, u32),
    ch: char,
    scale: u32,
    color: [f32; 4],
) {
    let (x, y) = origin;
    let rows = glyph(ch.to_ascii_uppercase());
    for (row, bits) in rows.iter().enumerate() {
        for col in 0..5u32 {
            if bits & (1 << (4 - col)) != 0 {
                for dy in 0..scale {
                    for dx in 0..scale {
                        blend_pixel(
                            rgba,
                            width,
                            height,
                            x + col * scale + dx,
                            y + row as u32 * scale + dy,
                            color,
                        );
                    }
                }
            }
        }
    }
}

fn glyph(ch: char) -> [u8; 7] {
    match ch {
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b00001, 0b00001, 0b11110,
        ],
        '6' => [
            0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ],
        '.' => [0, 0, 0, 0, 0, 0b00110, 0b00110],
        ':' => [0, 0b00110, 0b00110, 0, 0b00110, 0b00110, 0],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '%' => [
            0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011,
        ],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        '+' => [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
        '_' => [0, 0, 0, 0, 0, 0, 0b11111],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        ',' => [0, 0, 0, 0, 0b00110, 0b00110, 0b00100],
        '=' => [0, 0, 0b11111, 0, 0b11111, 0, 0],
        '|' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        _ => [0; 7],
    }
}

const SHADER: &str = r#"
struct Globals {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    key_dir: vec4<f32>,
    fill_dir: vec4<f32>,
    rim_dir: vec4<f32>,
    key_color: vec4<f32>,
    fill_color: vec4<f32>,
    rim_color: vec4<f32>,
    ambient_sky: vec4<f32>,
    ambient_ground: vec4<f32>,
    bg_top: vec4<f32>,
    bg_bottom: vec4<f32>,
    bg_glow: vec4<f32>,
    floor_base: vec4<f32>,
    floor_line: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;

struct MeshIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) material: vec4<f32>,
    @location(4) uv: vec2<f32>,
};

struct MeshOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) material: vec4<f32>,
    @location(4) uv: vec2<f32>,
};

@vertex
fn vs_mesh(in: MeshIn) -> MeshOut {
    var out: MeshOut;
    out.world_pos = in.position;
    out.clip = globals.view_proj * vec4<f32>(in.position, 1.0);
    out.normal = in.normal;
    out.color = in.color;
    out.material = in.material;
    out.uv = in.uv;
    return out;
}

fn distribution_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let denom = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / max(3.14159265 * denom * denom, 0.0001);
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn direct_light(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, radiance: vec3<f32>, base: vec3<f32>, roughness: f32, metallic: f32) -> vec3<f32> {
    let n_dot_l = max(dot(n, l), 0.0);
    if (n_dot_l <= 0.0) {
        return vec3<f32>(0.0);
    }
    let h = normalize(v + l);
    let n_dot_v = max(dot(n, v), 0.001);
    let n_dot_h = max(dot(n, h), 0.0);
    let v_dot_h = max(dot(v, h), 0.0);
    let f0 = mix(vec3<f32>(0.04), base, metallic);
    let d = distribution_ggx(n_dot_h, roughness);
    let f = fresnel_schlick(v_dot_h, f0);
    let k = (roughness + 1.0) * (roughness + 1.0) / 8.0;
    let gv = n_dot_v / (n_dot_v * (1.0 - k) + k);
    let gl = n_dot_l / (n_dot_l * (1.0 - k) + k);
    let spec = d * f * gv * gl / max(4.0 * n_dot_v * n_dot_l, 0.001);
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    return (kd * base / 3.14159265 + spec) * radiance * n_dot_l;
}

fn pattern_height(uv: vec2<f32>, id: f32) -> f32 {
    if (id < 0.5) {
        return 0.0;
    }
    if (id < 1.5) {
        // Denim twill: diagonal ribs with a subtle weft.
        let d = uv.x * 0.9 + uv.y * 0.55;
        return sin(d * 1.5) * 0.55 + sin(uv.y * 0.35) * 0.15;
    }
    if (id < 2.5) {
        // Knit rib: vertical wales and interlocking stitches.
        let wale = sin(uv.x * 2.0);
        let stitch = sin(uv.y * 2.8 + abs(sin(uv.x * 1.0)) * 2.0);
        return wale * 0.6 + stitch * 0.25;
    }
    if (id < 3.5) {
        // Wool: soft fuzzy noise.
        let n = sin(uv.x * 1.7 + sin(uv.y * 0.9) * 2.0) * sin(uv.y * 1.9 + sin(uv.x * 1.1) * 1.7);
        return n * 0.5 + sin((uv.x + uv.y) * 3.1) * 0.15;
    }
    if (id < 4.5) {
        // Leather grain: irregular cell-like creases.
        let a = sin(uv.x * 1.3 + sin(uv.y * 0.8) * 1.8);
        let b = sin(uv.y * 1.5 + sin(uv.x * 0.7) * 1.6);
        return a * b * 0.7 + sin((uv.x - uv.y) * 2.7) * 0.15;
    }
    if (id < 5.5) {
        // Organza: fine open weave.
        return sin(uv.x * 4.0) * sin(uv.y * 4.0) * 0.35;
    }
    // Neoprene: fine matte grain.
    return sin(uv.x * 2.1 + uv.y * 1.3) * 0.12;
}

@fragment
fn fs_mesh(in: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var n = normalize(in.normal);
    if (!front) {
        n = -n;
    }
    let v = normalize(globals.camera_pos.xyz - in.world_pos);
    let highlight = in.color.a;
    let roughness = clamp(in.material.x, 0.06, 1.0);
    let metallic = clamp(in.material.y, 0.0, 1.0);
    let sheen = clamp(in.material.z, 0.0, 1.0);
    let pattern_id = in.material.w;
    let uv = in.uv;
    let h0 = pattern_height(uv, pattern_id);
    let eps = 0.35;
    let hx = pattern_height(uv + vec2<f32>(eps, 0.0), pattern_id);
    let hy = pattern_height(uv + vec2<f32>(0.0, eps), pattern_id);
    let bump = vec3<f32>(hx - h0, hy - h0, 0.0) * 0.55;
    n = normalize(n + bump);
    var base = in.color.rgb * (1.0 + h0 * 0.10);
    let key = normalize(globals.key_dir.xyz);
    let fill = normalize(globals.fill_dir.xyz);
    let rim = normalize(globals.rim_dir.xyz);
    var color = vec3<f32>(0.0);
    color += direct_light(n, v, key, globals.key_color.rgb, base, roughness, metallic);
    color += direct_light(n, v, fill, globals.fill_color.rgb, base, roughness, metallic);
    color += direct_light(n, v, rim, globals.rim_color.rgb, base, roughness, metallic);
    let sky = mix(globals.ambient_sky.rgb, globals.ambient_ground.rgb, n.y * 0.5 + 0.5);
    let ambient = sky * base * (0.75 + 0.25 * (1.0 - roughness));
    color += ambient;
    let n_dot_v = max(dot(n, v), 0.0);
    let sheen_term = pow(1.0 - n_dot_v, 2.5) * sheen * 0.35 * vec3<f32>(0.95, 0.92, 0.88);
    color += sheen_term;
    if (highlight > 0.5) {
        color = mix(color, color * 1.18 + vec3<f32>(0.08, 0.055, 0.02), 0.55);
        color += pow(1.0 - n_dot_v, 2.0) * vec3<f32>(0.55, 0.42, 0.20) * 0.35;
    }
    color = color / (color + vec3<f32>(0.85));
    color = pow(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
    return vec4<f32>(color, 1.0);
}

struct LineIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
};

struct LineOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_line(in: LineIn) -> LineOut {
    var out: LineOut;
    out.clip = globals.view_proj * vec4<f32>(in.position, 1.0);
    out.color = in.color;
    return out;
}

@fragment
fn fs_line(in: LineOut) -> @location(0) vec4<f32> {
    return in.color;
}

struct BackgroundOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_background(@builtin(vertex_index) index: u32) -> BackgroundOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    var out: BackgroundOut;
    let p = positions[index];
    out.clip = vec4<f32>(p, 0.0, 1.0);
    out.uv = p * 0.5 + vec2<f32>(0.5);
    return out;
}

@fragment
fn fs_background(in: BackgroundOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    var color = mix(globals.bg_top.rgb, globals.bg_bottom.rgb, smoothstep(0.0, 1.0, uv.y));
    let center = vec2<f32>(0.52, 0.48);
    let d = distance(vec2<f32>(uv.x, uv.y * 0.9), center);
    let glow = exp(-d * d * 4.0);
    color += globals.bg_glow.rgb * glow;
    let vignette = smoothstep(0.95, 0.35, distance(uv, vec2<f32>(0.5)));
    let strength = select(0.28, 0.06, globals.params.z > 1.5);
    color *= 1.0 - strength + strength * vignette;
    return vec4<f32>(color, 1.0);
}

struct FloorIn {
    @location(0) position: vec3<f32>,
};

struct FloorOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
};

@vertex
fn vs_floor(in: FloorIn) -> FloorOut {
    var out: FloorOut;
    out.world = in.position;
    out.clip = globals.view_proj * vec4<f32>(in.position, 1.0);
    return out;
}

@fragment
fn fs_floor(in: FloorOut) -> @location(0) vec4<f32> {
    let p = in.world.xz;
    let r = length(p);
    let fade = 1.0 - smoothstep(1.4, 3.6, r);
    var grid = 0.0;
    if (globals.params.w < 0.5) {
        let minor = abs(fract(p.x * 10.0 + 0.5) - 0.5) / 10.0;
        let minor_z = abs(fract(p.y * 10.0 + 0.5) - 0.5) / 10.0;
        let major = abs(fract(p.x * 2.0 + 0.5) - 0.5) / 2.0;
        let major_z = abs(fract(p.y * 2.0 + 0.5) - 0.5) / 2.0;
        let w = 0.0035;
        let minor_line = 1.0 - smoothstep(0.0, w, min(minor, minor_z));
        let major_line = 1.0 - smoothstep(0.0, w * 0.8, min(major, major_z));
        grid = max(minor_line * 0.24, major_line * 0.5);
    }
    var color = mix(globals.floor_base.rgb, globals.floor_line.rgb, grid);
    // Soft elliptical contact shadow under the mannequin.
    let sx = p.x / 0.36;
    let sz = p.y / 0.24;
    let shadow = exp(-(sx * sx + sz * sz) * 2.2) * 0.7;
    color *= 1.0 - shadow;
    let alpha = clamp(fade * 0.92, 0.0, 1.0);
    return vec4<f32>(color, alpha);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use muslin_core::{create_pattern, simulate, SimConfig, TemplateKind};

    fn renderer_or_skip() -> Option<ViewportRenderer> {
        // Headless CI without a Vulkan/Metal/DX12 adapter skips the GPU tests.
        ViewportRenderer::new().ok()
    }

    fn tshirt_result() -> SimulationResult {
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        let config = SimConfig {
            avatar: true,
            steps: 30,
            iterations: 8,
            spacing_mm: 40.0,
            ..SimConfig::default()
        };
        simulate(&pattern, &config).unwrap()
    }

    #[test]
    fn renders_tshirt_avatar_to_rgba_and_png() {
        let Some(renderer) = renderer_or_skip() else {
            return;
        };
        println!("adapter: {}", renderer.adapter_description());
        let result = tshirt_result();
        let settings = RenderSettings {
            width: 480,
            height: 640,
            camera: Camera::default(),
            show_avatar: true,
            show_floor: true,
            ..RenderSettings::default()
        };
        let rgba = renderer
            .render_result_rgba(&result, None, &settings)
            .unwrap();
        assert_eq!(rgba.len(), 480 * 640 * 4);
        let first = [rgba[0], rgba[1], rgba[2]];
        assert!(rgba
            .as_chunks::<4>()
            .0
            .iter()
            .skip(1000)
            .any(|px| [px[0], px[1], px[2]] != first));
        let path =
            std::env::temp_dir().join(format!("muslin-render-test-{}.png", std::process::id()));
        renderer
            .render_result_to_png(&result, None, &settings, &path)
            .unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn camera_matrix_produces_finite_values() {
        let camera = Camera::default().sanitized();
        let m = view_projection(&camera, 1.0);
        assert!(m.iter().flatten().all(|v| v.is_finite()));
        assert!(camera.eye()[2] > 1.0);
    }

    #[test]
    fn camera_presets_orthographic_and_fit_work() {
        for preset in CameraPreset::ALL {
            let camera = Camera::preset(preset);
            assert!(camera.yaw_deg.is_finite());
            assert!(camera.pitch_deg.is_finite());
            let m = view_projection(&camera, 1.0);
            assert!(m.iter().flatten().all(|v| v.is_finite()));
        }
        let ortho = Camera {
            orthographic: true,
            ..Default::default()
        };
        let m = view_projection(&ortho, 1.5);
        assert!(m.iter().flatten().all(|v| v.is_finite()));
        assert_eq!(m[3][3], 1.0);
        let mut fit = Camera::preset(CameraPreset::Front);
        fit.fit_to_bounds([-0.4, 0.0, -0.2], [0.4, 1.8, 0.2], 1.0);
        assert!((fit.target_m[1] - 0.9).abs() < 1e-5);
        assert!(fit.distance_m > 1.0);
        let before = fit.distance_m;
        fit.focus([0.0, 1.0, 0.0], 0.2, 1.0);
        assert!(fit.distance_m < before);
    }

    #[test]
    fn fabric_materials_differ_and_parse_presets() {
        let denim = fabric_material(FabricKind::Denim);
        let silk = fabric_material(FabricKind::Silk);
        let leather = fabric_material(FabricKind::Leather);
        assert_ne!(denim.base_color, silk.base_color);
        assert_ne!(denim.pattern, silk.pattern);
        assert!(silk.roughness < denim.roughness);
        assert!(silk.sheen > denim.sheen);
        assert_ne!(leather.pattern, denim.pattern);
        for preset in CameraPreset::ALL {
            assert_eq!(preset.as_str().parse::<CameraPreset>().unwrap(), preset);
        }
        for preset in LightingPreset::ALL {
            assert_eq!(preset.as_str().parse::<LightingPreset>().unwrap(), preset);
        }
        for style in BackgroundStyle::ALL {
            assert_eq!(style.as_str().parse::<BackgroundStyle>().unwrap(), style);
        }
        for style in FloorStyle::ALL {
            assert_eq!(style.as_str().parse::<FloorStyle>().unwrap(), style);
        }
    }

    #[test]
    fn overlays_materials_and_turntable_render() {
        let Some(renderer) = renderer_or_skip() else {
            return;
        };
        let mut result = tshirt_result();
        assert!(!result.seam_lines.is_empty());
        result.pinned_particles = vec![0, 10];
        result.tacks = vec![ResultTack {
            id: "tack_test".to_owned(),
            a: 0,
            target: ResultTackTarget::Point { b: 10 },
        }];
        let base = RenderSettings {
            width: 240,
            height: 300,
            camera: Camera::preset(CameraPreset::Front),
            fabric: Some(FabricKind::Denim),
            lighting: LightingPreset::StudioSoftbox,
            background: BackgroundStyle::Studio,
            floor_style: FloorStyle::Grid,
            selected_piece: Some(0),
            show_selection: true,
            show_seams: true,
            show_pins: true,
            show_tacks: true,
            show_collision: true,
            show_wireframe: true,
            show_measurements: true,
            ..RenderSettings::default()
        };
        let rgba = renderer.render_result_rgba(&result, None, &base).unwrap();
        assert_eq!(rgba.len(), 240 * 300 * 4);
        let mut ortho = base.clone();
        ortho.camera.orthographic = true;
        ortho.lighting = LightingPreset::Dusk;
        ortho.background = BackgroundStyle::Clean;
        ortho.floor_style = FloorStyle::Plain;
        ortho.fabric = Some(FabricKind::KnitJersey);
        let rgba2 = renderer.render_result_rgba(&result, None, &ortho).unwrap();
        assert_ne!(rgba, rgba2);
        let dir =
            std::env::temp_dir().join(format!("muslin-turntable-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let frames = renderer
            .render_turntable_to_dir(&result, None, &base, &dir, 3, "frame")
            .unwrap();
        assert_eq!(frames.len(), 3);
        for (path, bytes) in &frames {
            assert!(path.exists());
            assert!(*bytes > 1000);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
