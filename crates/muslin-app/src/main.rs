//! `muslin-editor`: the Muslin desktop app and its headless screenshot path.

mod app;
mod icons;
mod screenshot;
mod theme;

use app::{FrameSelect, HeadlessSettings, MuslinApp, ViewMode};
use eframe::egui;
use muslin_core::{BodyPose, BodySize, FabricKind};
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
    headless: HeadlessSettings,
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
        headless: HeadlessSettings::default(),
    };
    let mut no_self_collision = false;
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
            "--fabric" => {
                let value = next("--fabric")?;
                args.headless.fabric = Some(
                    value
                        .parse::<FabricKind>()
                        .map_err(|err| format!("--fabric: {err}"))?,
                );
            }
            "--wind-speed" => {
                args.headless.wind_speed = Some(
                    next("--wind-speed")?
                        .parse()
                        .map_err(|_| "--wind-speed must be a number".to_owned())?,
                );
            }
            "--wind-gust" => {
                args.headless.wind_gust = Some(
                    next("--wind-gust")?
                        .parse()
                        .map_err(|_| "--wind-gust must be a number".to_owned())?,
                );
            }
            "--wind-direction" => {
                args.headless.wind_direction_deg = Some(
                    next("--wind-direction")?
                        .parse()
                        .map_err(|_| "--wind-direction must be degrees".to_owned())?,
                );
            }
            "--pressure" => {
                args.headless.pressure_pa = Some(
                    next("--pressure")?
                        .parse()
                        .map_err(|_| "--pressure must be a number in pascals".to_owned())?,
                );
            }
            "--pressure-pieces" => {
                let value = next("--pressure-pieces")?;
                args.headless.pressure_pieces = Some(
                    value
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect(),
                );
            }
            "--body-size" => {
                let value = next("--body-size")?;
                args.headless.body_size = Some(
                    value
                        .parse::<BodySize>()
                        .map_err(|err| format!("--body-size: {err}"))?,
                );
            }
            "--body-pose" => {
                let value = next("--body-pose")?;
                args.headless.body_pose = Some(
                    value
                        .parse::<BodyPose>()
                        .map_err(|err| format!("--body-pose: {err}"))?,
                );
            }
            "--steps" => {
                args.headless.steps = Some(
                    next("--steps")?
                        .parse()
                        .map_err(|_| "--steps must be a positive integer".to_owned())?,
                );
            }
            "--no-self-collision" => no_self_collision = true,
            "--layer-gap" => {
                args.headless.layer_gap_mm = Some(
                    next("--layer-gap")?
                        .parse()
                        .map_err(|_| "--layer-gap must be millimetres".to_owned())?,
                );
            }
            "--pattern" => args.pattern = Some(PathBuf::from(next("--pattern")?)),
            "--design-prompt" => {
                args.headless.design_prompt = Some(next("--design-prompt")?);
            }
            "--design-sketch" => {
                args.headless.design_sketch = Some(next("--design-sketch")?);
            }
            "--version" | "-V" => {
                println!("muslin-editor {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--help" | "-h" => {
                println!(
                    "muslin-editor: Muslin desktop pattern editor and 3D viewport\n\n\
                     Usage:\n  muslin-editor [pattern.muslin]\n  muslin-editor --screenshot <out.png> [--mode studio|3d|2d] [--frame last|mid|first] [--width N] [--height N] [--yaw DEG --pitch DEG --distance M] [--pattern FILE]\n      [--fabric cotton_poplin|denim|silk|knit_jersey|wool|leather|organza|neoprene] [--wind-speed M/S] [--wind-gust M/S] [--wind-direction DEG]\n      [--pressure PA] [--pressure-pieces a,b] [--body-size s|m|l] [--body-pose a_pose|t_pose|arms_down|sitting] [--no-self-collision] [--layer-gap MM] [--steps N]\n      [--design-prompt TEXT | --design-sketch FILE]\n\n\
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
    if no_self_collision {
        args.headless.self_collision = Some(false);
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
            &args.headless,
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
