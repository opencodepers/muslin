//! `muslin-editor`: the Muslin desktop app and its headless screenshot path.

mod app;
mod icons;
mod primitives;
mod run_link;
mod screenshot;
mod selection;
mod share_links;
mod spectrum;
#[allow(dead_code)]
mod spectrum_tokens;
#[cfg(test)]
mod window_tests;
mod workbench;

use app::{FrameSelect, HeadlessSettings, MuslinApp, ViewMode};
use eframe::egui;
use muslin_core::{
    AvatarMeasurements, BodyPose, BodySize, FabricKind, PoseBlend, PressureMode, SolverKind,
};
use muslin_render::{BackgroundStyle, Camera, CameraPreset, FloorStyle, LightingPreset};
use spectrum::ThemeMode;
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
    theme: Option<ThemeMode>,
    density: Option<String>,
}

fn parse_view_mode(value: &str) -> ViewMode {
    match value.to_ascii_lowercase().as_str() {
        "3d" | "view3d" => ViewMode::View3d,
        "2d" | "view2d" => ViewMode::View2d,
        "ai" | "generate" => ViewMode::Ai,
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
        theme: None,
        density: None,
    };
    let mut no_self_collision = false;
    let mut yaw: Option<f32> = None;
    let mut pitch: Option<f32> = None;
    let mut distance: Option<f32> = None;
    let mut avatar_file: Option<PathBuf> = None;
    let mut avatar_animation: Option<String> = None;
    let mut height_cm: Option<f64> = None;
    let mut chest_cm: Option<f64> = None;
    let mut waist_cm: Option<f64> = None;
    let mut hip_cm: Option<f64> = None;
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
            "--height-cm" => {
                height_cm = Some(
                    next("--height-cm")?
                        .parse()
                        .map_err(|_| "--height-cm must be a number".to_owned())?,
                );
            }
            "--chest-cm" => {
                chest_cm = Some(
                    next("--chest-cm")?
                        .parse()
                        .map_err(|_| "--chest-cm must be a number".to_owned())?,
                );
            }
            "--waist-cm" => {
                waist_cm = Some(
                    next("--waist-cm")?
                        .parse()
                        .map_err(|_| "--waist-cm must be a number".to_owned())?,
                );
            }
            "--hip-cm" => {
                hip_cm = Some(
                    next("--hip-cm")?
                        .parse()
                        .map_err(|_| "--hip-cm must be a number".to_owned())?,
                );
            }
            "--pose-blend" => {
                let value = next("--pose-blend")?;
                let parts: Vec<&str> = value.split(':').collect();
                if parts.len() != 3 {
                    return Err(
                        "--pose-blend must be FROM:TO:T, for example a-pose:t-pose:0.5".to_owned(),
                    );
                }
                let from = parts[0]
                    .parse::<BodyPose>()
                    .map_err(|err| format!("--pose-blend FROM: {err}"))?;
                let to = parts[1]
                    .parse::<BodyPose>()
                    .map_err(|err| format!("--pose-blend TO: {err}"))?;
                let t = parts[2]
                    .parse::<f64>()
                    .map_err(|_| "--pose-blend t must be a number".to_owned())?;
                let blend = PoseBlend { from, to, t };
                blend
                    .validate()
                    .map_err(|err| format!("--pose-blend: {err}"))?;
                args.headless.pose_blend = Some(blend);
            }
            "--piece-fabric" => {
                let value = next("--piece-fabric")?;
                let (piece, fabric) = value
                    .split_once('=')
                    .ok_or_else(|| "--piece-fabric must be PIECE=FABRIC".to_owned())?;
                let kind = fabric
                    .trim()
                    .parse::<FabricKind>()
                    .map_err(|err| format!("--piece-fabric {piece}: {err}"))?;
                args.headless
                    .piece_fabrics
                    .insert(piece.trim().to_owned(), kind);
            }
            "--pressure-mode" => {
                let value = next("--pressure-mode")?;
                args.headless.pressure_mode = Some(match value.to_ascii_lowercase().as_str() {
                    "direct" | "explicit" => PressureMode::Direct,
                    "implicit" | "cfl" => PressureMode::Implicit,
                    other => {
                        return Err(format!(
                            "--pressure-mode must be direct or implicit, got '{other}'"
                        ))
                    }
                });
            }
            "--solver" => {
                let value = next("--solver")?;
                args.headless.solver = Some(match value.to_ascii_lowercase().as_str() {
                    "pbd" => SolverKind::Pbd,
                    "xpbd" => SolverKind::Xpbd,
                    other => return Err(format!("--solver must be pbd or xpbd, got '{other}'")),
                });
            }
            "--export-format" => {
                args.headless.export_format = Some(next("--export-format")?);
            }
            "--export-out" => {
                args.headless.export_path = Some(PathBuf::from(next("--export-out")?));
            }
            "--ui-demo" => {
                args.headless.ui_demo = Some(next("--ui-demo")?);
            }
            "--theme" => {
                let value = next("--theme")?;
                args.theme = Some(ThemeMode::parse(&value).ok_or_else(|| {
                    format!("--theme must be system, light or dark, got '{value}'")
                })?);
            }
            "--density" => {
                let value = next("--density")?;
                if !value.eq_ignore_ascii_case("comfortable")
                    && !value.eq_ignore_ascii_case("compact")
                {
                    return Err(format!(
                        "--density must be comfortable or compact, got '{value}'"
                    ));
                }
                args.density = Some(value);
            }
            "--camera-preset" => {
                let value = next("--camera-preset")?;
                args.headless.camera_preset = Some(
                    value
                        .parse::<CameraPreset>()
                        .map_err(|err| format!("--camera-preset: {err}"))?,
                );
            }
            "--ortho" => args.headless.orthographic = Some(true),
            "--perspective" => args.headless.orthographic = Some(false),
            "--fit" => args.headless.fit_to_garment = Some(true),
            "--lighting" => {
                let value = next("--lighting")?;
                args.headless.lighting = Some(
                    value
                        .parse::<LightingPreset>()
                        .map_err(|err| format!("--lighting: {err}"))?,
                );
            }
            "--background" => {
                let value = next("--background")?;
                args.headless.background = Some(
                    value
                        .parse::<BackgroundStyle>()
                        .map_err(|err| format!("--background: {err}"))?,
                );
            }
            "--floor-style" => {
                let value = next("--floor-style")?;
                args.headless.floor_style = Some(
                    value
                        .parse::<FloorStyle>()
                        .map_err(|err| format!("--floor-style: {err}"))?,
                );
            }
            "--overlay" => {
                let value = next("--overlay")?;
                args.headless.overlays = Some(
                    value
                        .split(',')
                        .map(str::trim)
                        .filter(|item| !item.is_empty())
                        .map(str::to_owned)
                        .collect(),
                );
            }
            "--selected-piece" => {
                args.headless.selected_piece = Some(
                    next("--selected-piece")?
                        .parse()
                        .map_err(|_| "--selected-piece must be an index".to_owned())?,
                );
            }
            "--turntable" => {
                args.headless.turntable_frames = Some(
                    next("--turntable")?
                        .parse()
                        .map_err(|_| "--turntable must be a frame count".to_owned())?,
                );
            }
            "--turntable-dir" => {
                args.headless.turntable_dir = Some(PathBuf::from(next("--turntable-dir")?));
            }
            "--turntable-prefix" => {
                args.headless.turntable_prefix = Some(next("--turntable-prefix")?);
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
            "--avatar-file" => {
                avatar_file = Some(PathBuf::from(next("--avatar-file")?));
            }
            "--avatar-animation" => {
                avatar_animation = Some(next("--avatar-animation")?);
            }
            "--hide-avatar" => {
                args.headless.show_avatar = Some(false);
            }
            "--version" | "-V" => {
                println!("muslin-editor {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--help" | "-h" => {
                println!(
                    "muslin-editor: Muslin desktop pattern editor and 3D viewport\n\n\
                     Usage:\n  muslin-editor [pattern.muslin]\n  muslin-editor --screenshot <out.png> [--mode studio|3d|2d] [--frame last|mid|first] [--width N] [--height N] [--yaw DEG --pitch DEG --distance M] [--pattern FILE]\n      [--camera-preset front|back|side|three-quarter] [--ortho|--perspective] [--fit] [--lighting studio|dusk|neutral] [--background studio|neutral|clean] [--floor-style grid|plain|none]\n      [--overlay selection,seams,pins,tacks,collision,wireframe,measurements|all|none] [--selected-piece N] [--turntable N --turntable-dir DIR --turntable-prefix PREFIX]\n      [--fabric cotton_poplin|denim|silk|knit_jersey|wool|leather|organza|neoprene] [--wind-speed M/S] [--wind-gust M/S] [--wind-direction DEG]\n      [--pressure PA] [--pressure-pieces a,b] [--pressure-mode direct|implicit] [--solver pbd|xpbd] [--body-size s|m|l] [--body-pose a_pose|t_pose|arms_down|sitting]\n      [--height-cm CM --chest-cm CM --waist-cm CM --hip-cm CM] [--pose-blend FROM:TO:T] [--piece-fabric PIECE=FABRIC ...]\n      [--export-format obj|retopo|gltf|glb|obj-frames|animation-cache --export-out PATH] [--ui-demo generate|generate-input|generate-pattern|generate-sew|generate-sim|generate-retopo|generate-uv|generate-uv-edit|generate-texture|generate-export|sewing|mismatch|measurements|export-dialog|export-retopo|dart|sewing-timing|tack-drag|pleat-drag|trim|blocks|rig|pattern|pattern-markings|layer-stack|motion|grading|dart-pleat|motion-import|rig-ik|rig-ik-drag|rig-clips|rig-paint|studio|studio-overlays|validation|library|save-as|dirty|auto-fit|settings|physics|run-link-short]\n      [--theme system|light|dark] [--density comfortable|compact]\n      [--no-self-collision] [--layer-gap MM] [--steps N] [--design-prompt TEXT | --design-sketch FILE]\n\n\
                     With --screenshot the app runs its real UI code through a headless wgpu offscreen target (no display server needed).\n      Set MUSLIN_LIBRARY to override the pattern library folder (default ~/.muslin/patterns)."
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
    if let Some(path) = &avatar_file {
        let avatar =
            muslin_core::load_avatar_file_with_clip(path, 1.78, avatar_animation.as_deref())
                .map_err(|err| format!("--avatar-file {}: {err}", path.display()))?;
        args.headless.imported_avatar = Some(avatar);
    }
    if height_cm.is_some() || chest_cm.is_some() || waist_cm.is_some() || hip_cm.is_some() {
        let base =
            AvatarMeasurements::for_size(args.headless.body_size.unwrap_or(BodySize::Medium));
        let custom = AvatarMeasurements {
            height_cm: height_cm.unwrap_or(base.height_cm),
            chest_cm: chest_cm.unwrap_or(base.chest_cm),
            waist_cm: waist_cm.unwrap_or(base.waist_cm),
            hip_cm: hip_cm.unwrap_or(base.hip_cm),
        };
        custom
            .validate()
            .map_err(|err| format!("custom measurements: {err}"))?;
        args.headless.avatar_measurements = Some(custom);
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
    let parsed = match parse_args() {
        Ok(args) => args,
        Err(err) => {
            eprintln!("muslin-editor: {err}");
            return ExitCode::from(2);
        }
    };
    if let Some(d) = &parsed.density {
        spectrum::set_compact_density(d.eq_ignore_ascii_case("compact"));
    }
    let args = parsed;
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
            args.theme.unwrap_or_else(spectrum::load_theme_preference),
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
    let theme_mode = args.theme.unwrap_or_else(spectrum::load_theme_preference);
    let live_demo = args.headless.ui_demo.clone();
    let result = eframe::run_native(
        "Muslin",
        options,
        Box::new(move |cc| {
            spectrum::setup(&cc.egui_ctx, theme_mode);
            let mut app = MuslinApp::new(initial.clone(), live_demo.is_none());
            app.set_theme_mode(theme_mode);
            if let Some(demo) = &live_demo {
                app.configure_live_demo(demo);
            }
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
