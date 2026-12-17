//! wgpu 3D viewport renderer for Muslin.
//!
//! The same renderer runs in the desktop editor and in `muslin render-3d`. It needs no window
//! or display server: it creates a wgpu device, renders into an offscreen texture, reads the
//! pixels back, and writes a PNG. On machines with no GPU it uses software Vulkan (lavapipe).

use bytemuck::{Pod, Zeroable};
use muslin_core::avatar::{
    mannequin_custom, AvatarMeasurements, BodyPose, BodyPrimitive, BodySize, PoseBlend,
};
use muslin_core::{ResultPieceRegion, SimulationResult, Vec3};
use std::borrow::Cow;
use std::path::Path;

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
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw_deg: 24.0,
            pitch_deg: 7.0,
            distance_m: 3.55,
            target_m: [0.0, 0.96, 0.0],
            fov_deg: 30.0,
        }
    }
}

impl Camera {
    /// Validate and normalise camera values for rendering.
    pub fn sanitized(self) -> Self {
        Self {
            yaw_deg: self.yaw_deg,
            pitch_deg: self.pitch_deg.clamp(-80.0, 80.0),
            distance_m: self.distance_m.clamp(0.4, 40.0),
            target_m: self.target_m,
            fov_deg: self.fov_deg.clamp(10.0, 80.0),
        }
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

/// Display settings for one render.
#[derive(Clone, Copy, Debug, PartialEq)]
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
        }
    }
}

/// Cloth geometry to draw. Positions are in metres; triangles index into positions.
pub struct ClothFrame<'a> {
    /// Current particle positions in metres.
    pub positions: &'a [Vec3],
    /// Triangle vertex indices.
    pub triangles: &'a [[u32; 3]],
    /// Piece regions and names, used for grouping and fabric colour.
    pub pieces: &'a [ResultPieceRegion],
}

/// A wgpu device, queue, and pipelines for rendering cloth plus the avatar mannequin.
pub struct ViewportRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_info: wgpu::AdapterInfo,
    mesh_pipeline: wgpu::RenderPipeline,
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
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends,
        ..Default::default()
    });
    let mut adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        })
        .await;
    if adapter.is_none() {
        adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
            })
            .await;
    }
    let adapter = adapter.ok_or_else(|| "no graphics adapter available".to_owned())?;
    let adapter_info = adapter.get_info();
    let (device, queue) = adapter
        .request_device(
            &wgpu::DeviceDescriptor {
                label: Some("muslin-viewport-device"),
                required_features: wgpu::Features::empty(),
                required_limits: adapter.limits(),
                memory_hints: wgpu::MemoryHints::default(),
            },
            None,
        )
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
            bind_group_layouts: &[&uniform_layout],
            push_constant_ranges: &[],
        });

        let target_format = wgpu::TextureFormat::Rgba8Unorm;
        let depth_stencil = |write: bool, compare: wgpu::CompareFunction| {
            Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: write,
                depth_compare: compare,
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
            multiview: None,
            cache: None,
        });

        let floor_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("muslin-floor-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_floor"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<FloorVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                }],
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
            multiview: None,
            cache: None,
        });

        let mesh_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("muslin-mesh-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_mesh"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<MeshVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x2
                    ],
                }],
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
            multiview: None,
            cache: None,
        });

        Self {
            device,
            queue,
            adapter_info,
            mesh_pipeline,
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

        let (vertices, indices) = build_scene_vertices(
            cloth,
            settings.show_avatar,
            settings.body_size,
            settings.body_pose,
            settings.avatar_measurements,
            settings.pose_blend,
        );
        let vertex_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("muslin-scene-vertices"),
            size: (vertices.len() * std::mem::size_of::<MeshVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !vertices.is_empty() {
            self.queue
                .write_buffer(&vertex_buffer, 0, bytemuck::cast_slice(&vertices));
        }
        let index_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("muslin-scene-indices"),
            size: (indices.len() * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !indices.is_empty() {
            self.queue
                .write_buffer(&index_buffer, 0, bytemuck::cast_slice(&indices));
        }

        let floor = if settings.show_floor {
            let size = 8.0_f32;
            vec![
                FloorVertex {
                    position: [-size, 0.0, -size],
                },
                FloorVertex {
                    position: [size, 0.0, -size],
                },
                FloorVertex {
                    position: [size, 0.0, size],
                },
                FloorVertex {
                    position: [-size, 0.0, size],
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
        let globals = Globals {
            view_proj,
            camera_pos: [eye[0], eye[1], eye[2], 1.0],
            key_dir: normalize4([0.35, 0.78, 0.52, 0.0]),
            fill_dir: normalize4([-0.65, 0.25, 0.35, 0.0]),
            params: [width as f32, height as f32, 0.0, 0.0],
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
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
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
        let _ = self.device.poll(wgpu::Maintain::wait());
        rx.recv()
            .map_err(|err| format!("readback channel failed: {err}"))?
            .map_err(|err| format!("readback failed: {err}"))?;
        let mapped = slice.get_mapped_range();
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
        let frame = ClothFrame {
            positions: positions.unwrap_or(&result.positions_m),
            triangles: &result.triangles,
            pieces: &result.pieces,
        };
        let mut effective = *settings;
        effective.body_size = result.config.body_size;
        effective.body_pose = result.config.body_pose;
        effective.avatar_measurements = result.config.avatar_measurements;
        effective.pose_blend = result.config.pose_blend;
        self.render_rgba(Some(&frame), &effective)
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
    params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MeshVertex {
    position: [f32; 3],
    normal: [f32; 3],
    color: [f32; 4],
    material: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FloorVertex {
    position: [f32; 3],
}

fn build_scene_vertices(
    cloth: Option<&ClothFrame<'_>>,
    show_avatar: bool,
    body_size: BodySize,
    body_pose: BodyPose,
    avatar_measurements: Option<AvatarMeasurements>,
    pose_blend: Option<PoseBlend>,
) -> (Vec<MeshVertex>, Vec<u32>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    if show_avatar {
        let color = srgb_to_linear([0.72, 0.70, 0.67]);
        for part in mannequin_custom(body_size, body_pose, avatar_measurements, pose_blend) {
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
        let palette = [
            [0.847, 0.765, 0.647], // muslin
            [0.800, 0.722, 0.612], // warm muslin shadow piece
            [0.667, 0.722, 0.757], // steel sleeve
            [0.612, 0.678, 0.627], // sage sleeve
        ];
        let offset = vertices.len() as u32;
        for (index, position) in cloth.positions.iter().enumerate() {
            let piece_index = cloth
                .pieces
                .iter()
                .position(|piece| {
                    index >= piece.particle_range[0] && index < piece.particle_range[1]
                })
                .unwrap_or(0);
            let base = palette[piece_index % palette.len()];
            let normal = if normals[index].length_sq() > 1e-18 {
                normals[index].normalize_or_zero()
            } else {
                Vec3::up()
            };
            vertices.push(MeshVertex {
                position: [position.x as f32, position.y as f32, position.z as f32],
                normal: [normal.x as f32, normal.y as f32, normal.z as f32],
                color: [
                    srgb_to_linear(base)[0],
                    srgb_to_linear(base)[1],
                    srgb_to_linear(base)[2],
                    1.0,
                ],
                material: [0.78, 0.0],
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
    }
    (vertices, indices)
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
        color: [color[0], color[1], color[2], 1.0],
        material: [roughness, metallic],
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
    // (distance along the axis from the midpoint, radial distance, normal axial component)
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
    let proj = perspective_rh_zo(camera.fov_deg.to_radians(), aspect, 0.05, 60.0);
    mul_mat4(proj, view)
}

const SHADER: &str = r#"
struct Globals {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    key_dir: vec4<f32>,
    fill_dir: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;

struct MeshIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) material: vec2<f32>,
};

struct MeshOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) material: vec2<f32>,
};

@vertex
fn vs_mesh(in: MeshIn) -> MeshOut {
    var out: MeshOut;
    out.world_pos = in.position;
    out.clip = globals.view_proj * vec4<f32>(in.position, 1.0);
    out.normal = in.normal;
    out.color = in.color;
    out.material = in.material;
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

@fragment
fn fs_mesh(in: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var n = normalize(in.normal);
    if (!front) {
        n = -n;
    }
    let v = normalize(globals.camera_pos.xyz - in.world_pos);
    let base = in.color.rgb;
    let roughness = clamp(in.material.x, 0.06, 1.0);
    let metallic = clamp(in.material.y, 0.0, 1.0);
    let key = normalize(globals.key_dir.xyz);
    let fill = normalize(globals.fill_dir.xyz);
    let rim = normalize(vec3<f32>(-0.35, 0.35, -0.85));
    var color = vec3<f32>(0.0);
    color += direct_light(n, v, key, vec3<f32>(1.05, 0.98, 0.90) * 3.3, base, roughness, metallic);
    color += direct_light(n, v, fill, vec3<f32>(0.72, 0.82, 1.0) * 0.95, base, roughness, metallic);
    color += direct_light(n, v, rim, vec3<f32>(0.95, 0.90, 0.82) * 1.45, base, roughness, metallic);
    let sky = mix(vec3<f32>(0.055, 0.060, 0.070), vec3<f32>(0.13, 0.14, 0.16), n.y * 0.5 + 0.5);
    let ambient = sky * base * (0.75 + 0.25 * (1.0 - roughness));
    color += ambient;
    let n_dot_v = max(dot(n, v), 0.0);
    let sheen = pow(1.0 - n_dot_v, 3.0) * 0.05 * vec3<f32>(0.9, 0.85, 0.78);
    color += sheen * (1.0 - roughness * 0.5);
    color = color / (color + vec3<f32>(0.85));
    color = pow(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
    return vec4<f32>(color, 1.0);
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
    let top = vec3<f32>(0.045, 0.046, 0.050);
    let bottom = vec3<f32>(0.075, 0.077, 0.083);
    var color = mix(top, bottom, smoothstep(0.0, 1.0, uv.y));
    let center = vec2<f32>(0.52, 0.48);
    let d = distance(vec2<f32>(uv.x, uv.y * 0.9), center);
    let glow = exp(-d * d * 4.0) * 0.055;
    color += vec3<f32>(0.82, 0.80, 0.76) * glow;
    let vignette = smoothstep(0.95, 0.35, distance(uv, vec2<f32>(0.5)));
    color *= 0.72 + 0.28 * vignette;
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
    let minor = abs(fract(p.x * 10.0 + 0.5) - 0.5) / 10.0;
    let minor_z = abs(fract(p.y * 10.0 + 0.5) - 0.5) / 10.0;
    let major = abs(fract(p.x * 2.0 + 0.5) - 0.5) / 2.0;
    let major_z = abs(fract(p.y * 2.0 + 0.5) - 0.5) / 2.0;
    let w = 0.0035;
    let minor_line = 1.0 - smoothstep(0.0, w, min(minor, minor_z));
    let major_line = 1.0 - smoothstep(0.0, w * 0.8, min(major, major_z));
    let grid = max(minor_line * 0.24, major_line * 0.5);
    let base = vec3<f32>(0.052, 0.054, 0.060);
    let line = vec3<f32>(0.16, 0.165, 0.18);
    var color = mix(base, line, grid);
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

    #[test]
    fn renders_tshirt_avatar_to_rgba_and_png() {
        let Ok(renderer) = ViewportRenderer::new() else {
            // Headless CI without a Vulkan/Metal/DX12 adapter skips the GPU test.
            return;
        };
        println!("adapter: {}", renderer.adapter_description());
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        let config = SimConfig {
            avatar: true,
            steps: 90,
            iterations: 10,
            spacing_mm: 30.0,
            ..SimConfig::default()
        };
        let result = simulate(&pattern, &config).unwrap();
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
        // Pixels should not all be the same colour.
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
}
