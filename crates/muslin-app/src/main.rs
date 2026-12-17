//! `muslin-editor`: the Muslin desktop app and its headless screenshot path.

mod app;
mod icons;
mod screenshot;
mod theme;

use app::{FrameSelect, MuslinApp, ViewMode};
use eframe::egui;
use muslin_render::Camera;
use std::path::PathBuf;
use std::process::ExitCode;

struct Args {
    pattern: Option<PathBuf>,
    screenshot: Option<PathBuf>,
    width: u32,
    height: u32,
    mode: ViewMode,
    frame: FrameSelect,
    camera: Option<Camera>,
}

fn parse_view_mode(value: &str) -> ViewMode {
    match value.to_ascii_lowercase().as_str() {
        "3d" | "view3d" => ViewMode::View3d,
        "2d" | "view2d" => ViewMode::View2d,
        _ => ViewMode::Studio,
    }
}

fn parse_frame(value: &str) -> FrameSelect {
    match value.to_ascii_lowercase().as_str() {
        "mid" => FrameSelect::Mid,
        "first" | "0" => FrameSelect::First,
        _ => FrameSelect::Last,
    }
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        pattern: None,
        screenshot: None,
        width: 1600,
        height: 1000,
        mode: ViewMode::Studio,
        frame: FrameSelect::Last,
        camera: None,
    };
    let mut yaw: Option<f32> = None;
    let mut pitch: Option<f32> = None;
    let mut distance: Option<f32> = None;
    let mut items = std::env::args().skip(1);
    while let Some(item) = items.next() {
        let mut next = |name: &str| -> Result<String, String> {
            items
                .next()
                .ok_or_else(|| format!("missing value for {name}"))
        };
        match item.as_str() {
            "--screenshot" => args.screenshot = Some(PathBuf::from(next("--screenshot")?)),
            "--width" => {
                args.width = next("--width")?
                    .parse()
                    .map_err(|_| "--width must be a positive integer".to_owned())?
            }
            "--height" => {
                args.height = next("--height")?
                    .parse()
                    .map_err(|_| "--height must be a positive integer".to_owned())?
            }
            "--mode" => args.mode = parse_view_mode(&next("--mode")?),
            "--frame" => args.frame = parse_frame(&next("--frame")?),
            "--yaw" => {
                yaw = Some(
                    next("--yaw")?
                        .parse()
                        .map_err(|_| "--yaw must be a number".to_owned())?,
                )
            }
            "--pitch" => {
                pitch = Some(
                    next("--pitch")?
                        .parse()
                        .map_err(|_| "--pitch must be a number".to_owned())?,
                )
            }
            "--distance" => {
                distance = Some(
                    next("--distance")?
                        .parse()
                        .map_err(|_| "--distance must be a number".to_owned())?,
                )
            }
            "--pattern" => args.pattern = Some(PathBuf::from(next("--pattern")?)),
            "--version" | "-V" => {
                println!("muslin-editor {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--help" | "-h" => {
                println!(
                    "muslin-editor: Muslin desktop pattern editor and 3D viewport\n\n\
                     Usage:\n  muslin-editor [pattern.muslin]\n  muslin-editor --screenshot <out.png> [--mode studio|3d|2d] [--frame last|mid|first] [--width N] [--height N] [--yaw DEG --pitch DEG --distance M] [--pattern FILE]\n\n\
                     With --screenshot the app runs its real UI code through a headless wgpu offscreen target (no display server needed)."
                );
                std::process::exit(0);
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown argument '{other}' (try --help)"));
            }
            other => args.pattern = Some(PathBuf::from(other)),
        }
    }
    if yaw.is_some() || pitch.is_some() || distance.is_some() {
        let mut camera = Camera::default();
        if let Some(value) = yaw {
            camera.yaw_deg = value;
        }
        if let Some(value) = pitch {
            camera.pitch_deg = value;
        }
        if let Some(value) = distance {
            camera.distance_m = value;
        }
        args.camera = Some(camera);
    }
    Ok(args)
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(2);
        }
    };
    if let Some(out) = args.screenshot {
        match screenshot::render_screenshot(
            &out,
            args.width,
            args.height,
            args.mode,
            args.frame,
            args.camera,
            args.pattern,
        ) {
            Ok(()) => return ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::from(1);
            }
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1120.0, 700.0])
            .with_title("Muslin"),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    let initial = args.pattern;
    let result = eframe::run_native(
        "Muslin",
        options,
        Box::new(move |cc| {
            theme::setup(&cc.egui_ctx);
            let app = MuslinApp::new(initial.clone(), true);
            Ok(Box::new(app))
        }),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: could not start the editor window: {err}");
            ExitCode::from(1)
        }
    }
}
