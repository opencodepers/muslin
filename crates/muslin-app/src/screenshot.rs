//! Headless screenshot path for the editor. It runs the real `MuslinApp::ui` code through an
//! offscreen egui-wgpu render target, so showcase images come from the app without a display.

use crate::app::{FrameSelect, HeadlessSettings, MuslinApp, ViewMode};
use crate::spectrum::{self, ThemeMode};
use eframe::egui::{self, Pos2, Rect, Vec2};
use muslin_render::write_png;
use std::path::Path;

#[allow(clippy::too_many_arguments)]
pub fn render_screenshot(
    out: &Path,
    width: u32,
    height: u32,
    mode: ViewMode,
    frame_select: FrameSelect,
    camera: Option<muslin_render::Camera>,
    pattern_path: Option<std::path::PathBuf>,
    headless_settings: &HeadlessSettings,
    theme_mode: ThemeMode,
) -> Result<(), String> {
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err("screenshot dimensions must be between 1 and 4096".to_owned());
    }
    let ctx = egui::Context::default();
    spectrum::setup(&ctx, theme_mode);
    ctx.set_pixels_per_point(1.0);
    let mut app = MuslinApp::new(pattern_path, false);
    app.set_theme_mode(theme_mode);
    app.prepare_headless(width, height, mode, frame_select, headless_settings)?;
    if let Some(mut camera) = camera {
        if let Some(preset) = headless_settings.camera_preset {
            camera.apply_preset(preset);
        }
        if let Some(orthographic) = headless_settings.orthographic {
            camera.orthographic = orthographic;
        }
        app.set_camera(camera);
    }
    if let Some(px) = app.viewport_pixel_size(width, height) {
        app.prerender_viewport(&ctx, px)?;
    }
    app.prerender_ai_preview(&ctx)?;
    if let Some(frames) = headless_settings.turntable_frames {
        if frames > 0 {
            let dir = headless_settings
                .turntable_dir
                .clone()
                .unwrap_or_else(|| std::path::PathBuf::from("turntable"));
            let prefix = headless_settings
                .turntable_prefix
                .as_deref()
                .unwrap_or("frame");
            let px = app
                .viewport_pixel_size(width, height)
                .unwrap_or([1400, 1400]);
            let count = app.render_turntable_to_dir(&dir, frames, prefix, px)?;
            println!(
                "Wrote {count} turntable frames to {} ({} x {})",
                dir.display(),
                px[0],
                px[1]
            );
        }
    }
    // Create the GPU device before running egui: an early return after a
    // `ctx.run_ui` would drop an unapplied TexturesDelta and hide this error.
    let (device, queue, adapter_info) = muslin_render::create_headless_gpu()
        .map_err(|err| format!("creating wgpu device for screenshot: {err}"))?;
    let raw_input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            Pos2::ZERO,
            Vec2::new(width as f32, height as f32),
        )),
        ..Default::default()
    };
    // Run one warm-up pass so anchored windows and scroll-to-focus requests settle, then run the
    // pass whose paint jobs are captured.
    let mut warmup = ctx.run_ui(raw_input.clone(), |ui| {
        app.ui(ui);
    });
    let mut full_output = ctx.run_ui(raw_input, |ui| {
        app.ui(ui);
    });
    let paint_jobs = ctx.tessellate(full_output.shapes, 1.0);

    println!(
        "screenshot device: {} ({:?}, {:?})",
        adapter_info.name, adapter_info.backend, adapter_info.device_type
    );
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut renderer = egui_wgpu::Renderer::new(
        &device,
        format,
        egui_wgpu::RendererOptions {
            msaa_samples: 1,
            depth_stencil_format: None,
            dithering: false,
            predictable_texture_filtering: false,
        },
    );
    for (id, deltas) in warmup
        .textures_delta
        .set
        .iter()
        .chain(full_output.textures_delta.set.iter())
    {
        for delta in deltas {
            renderer.update_texture(&device, &queue, *id, delta);
        }
    }
    for id in warmup
        .textures_delta
        .free
        .iter()
        .chain(full_output.textures_delta.free.iter())
    {
        renderer.free_texture(id);
    }
    // epaint 0.38 panics when a TexturesDelta with unapplied entries is dropped.
    warmup.textures_delta.clear();
    full_output.textures_delta.clear();
    let screen_descriptor = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [width, height],
        pixels_per_point: 1.0,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("muslin-screenshot"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("muslin-screenshot-encoder"),
    });
    let user_cmd_bufs = renderer.update_buffers(
        &device,
        &queue,
        &mut encoder,
        &paint_jobs,
        &screen_descriptor,
    );
    {
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("muslin-screenshot-pass"),
            multiview_mask: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: spectrum::bg().r() as f64 / 255.0,
                        g: spectrum::bg().g() as f64 / 255.0,
                        b: spectrum::bg().b() as f64 / 255.0,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        renderer.render(&mut pass.forget_lifetime(), &paint_jobs, &screen_descriptor);
    }
    let unpadded = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("muslin-screenshot-readback"),
        size: padded as u64 * height as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(
        user_cmd_bufs
            .into_iter()
            .chain(std::iter::once(encoder.finish())),
    );
    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv()
        .map_err(|err| format!("screenshot readback channel: {err}"))?
        .map_err(|err| format!("screenshot readback: {err}"))?;
    let mapped = slice
        .get_mapped_range()
        .map_err(|err| format!("screenshot readback map: {err}"))?;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height as usize {
        let start = row * padded as usize;
        rgba.extend_from_slice(&mapped[start..start + unpadded as usize]);
    }
    drop(mapped);
    readback.unmap();
    let bytes = write_png(out, width, height, &rgba)?;
    println!(
        "Wrote screenshot {} ({} x {}, {} bytes)",
        out.display(),
        width,
        height,
        bytes
    );
    Ok(())
}
