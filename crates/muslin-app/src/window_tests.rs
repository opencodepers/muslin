//! Real desktop window snapshot tests with `egui_kittest`.
//!
//! Each test drives the real `MuslinApp` through its `eframe::App` implementation in a
//! 1440 x 900 light-theme window, renders the frame with `egui_kittest`'s wgpu renderer and
//! compares it with a committed reference image under `tests/snapshots/`. A layout break in the
//! pattern list, the 2D view, the 3D viewport, or the properties panel changes pixels and fails
//! the test.
//!
//! The window snapshot is compared pixel by pixel with a small per-pixel colour tolerance
//! (see `kittest.toml` at the workspace root). The GPU adapter label is cleared in the test
//! so the reference image does not depend on the machine that runs it.
//!
//! The committed reference images are Linux software-wgpu renders. Text rasterisation and the
//! 3D viewport differ on Windows (CI measured 2,881 to 3,317 pixels above the 1.0 threshold
//! against the Linux references), so on non-Linux systems the tests skip with a printed message
//! instead of failing on font rendering; run `UPDATE_SNAPSHOTS=1` on that OS to add platform
//! references there. Linux CI runs and compares all four snapshots.
//!
//! Reference images are updated with `UPDATE_SNAPSHOTS=1 cargo test -p muslin-app window`.
//! Machines without a Vulkan/Metal/DX12 adapter (no wgpu adapter) skip with a printed message.

use crate::app::{FrameSelect, HeadlessSettings, MuslinApp, ViewMode};
use crate::spectrum::{self, ThemeMode};
use egui_kittest::Harness;

const WIDTH: f32 = 1440.0;
const HEIGHT: f32 = 900.0;

/// True on Linux, where the committed reference images were rendered. Other systems skip the
/// comparison with a printed message because text rasterisation differs from the Linux references.
fn platform_reference_available() -> bool {
    if cfg!(target_os = "linux") {
        return true;
    }
    eprintln!(
        "skipping desktop window snapshot test on {}: committed reference images are Linux software-wgpu renders; run UPDATE_SNAPSHOTS=1 on this OS to add platform references",
        std::env::consts::OS
    );
    false
}

/// True when a headless wgpu adapter exists. Without one the GPU snapshot tests skip and say so.
fn gpu_adapter_available() -> bool {
    match muslin_render::create_headless_gpu() {
        Ok(_) => true,
        Err(err) => {
            eprintln!("skipping desktop window snapshot test: no wgpu adapter ({err})");
            false
        }
    }
}

/// Build a harness that runs the real app UI in a 1440 x 900 light-theme window.
/// `inspector_scroll` is the inspector scroll offset in points before the first frame.
fn build_harness(
    mode: ViewMode,
    steps: usize,
    inspector_scroll: f32,
) -> Harness<'static, MuslinApp> {
    let settings = HeadlessSettings {
        steps: Some(steps),
        ..HeadlessSettings::default()
    };
    Harness::builder()
        .with_size(egui::Vec2::new(WIDTH, HEIGHT))
        .with_pixels_per_point(1.0)
        .with_theme(egui::Theme::Light)
        // The app has unlabelled combo boxes; snapshot tests compare pixels, not AccessKit names.
        .with_accessibility_check(false)
        .with_render_cursor(false)
        .wgpu()
        .build_eframe(move |cc| {
            spectrum::setup(&cc.egui_ctx, ThemeMode::Light);
            let mut app = MuslinApp::new(None, false);
            app.set_theme_mode(ThemeMode::Light);
            app.prepare_headless(
                WIDTH as u32,
                HEIGHT as u32,
                mode,
                FrameSelect::Last,
                &settings,
            )
            .expect("headless app preparation");
            if let Some(px) = app.viewport_pixel_size(WIDTH as u32, HEIGHT as u32) {
                app.prerender_viewport(&cc.egui_ctx, px)
                    .expect("headless 3D viewport render");
            }
            app.prepare_window_snapshot(inspector_scroll);
            app
        })
}

/// Let the layout settle (scroll areas and panels take a few frames), then compare.
fn settle_and_snapshot(harness: &mut Harness<'static, MuslinApp>, name: &str) {
    harness.run_steps(10);
    harness.snapshot(name);
}

#[test]
fn window_snapshot_pattern_list() {
    if !platform_reference_available() || !gpu_adapter_available() {
        return;
    }
    // Scroll past the top inspector sections to the pieces list.
    let mut harness = build_harness(ViewMode::Studio, 6, 800.0);
    settle_and_snapshot(&mut harness, "desktop-pattern-list");
}

#[test]
fn window_snapshot_2d_view_with_piece() {
    if !platform_reference_available() || !gpu_adapter_available() {
        return;
    }
    let mut harness = build_harness(ViewMode::View2d, 6, 0.0);
    settle_and_snapshot(&mut harness, "desktop-2d-view");
}

#[test]
fn window_snapshot_3d_view_with_drape() {
    if !platform_reference_available() || !gpu_adapter_available() {
        return;
    }
    // 24 steps gives a draped T-shirt on the avatar in the viewport.
    let mut harness = build_harness(ViewMode::View3d, 24, 0.0);
    settle_and_snapshot(&mut harness, "desktop-3d-view");
}

#[test]
fn window_snapshot_properties_panel() {
    if !platform_reference_available() || !gpu_adapter_available() {
        return;
    }
    // Scroll to the selected piece properties under the pieces list.
    let mut harness = build_harness(ViewMode::Studio, 6, 860.0);
    settle_and_snapshot(&mut harness, "desktop-properties-panel");
}
