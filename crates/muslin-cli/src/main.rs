//! `muslin` binary entry point.

mod batch;
mod cli;
mod ops;

use anyhow::{bail, Context, Result};
use cli::{Cli, Command, MeshOutputArg};
use muslin_core::Pattern;
use muslin_mcp::McpServer;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

fn apply_overlay_list(settings: &mut muslin_render::RenderSettings, list: &str) {
    settings.show_selection = false;
    settings.show_seams = false;
    settings.show_pins = false;
    settings.show_tacks = false;
    settings.show_collision = false;
    settings.show_wireframe = false;
    settings.show_measurements = false;
    for name in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        match name.to_ascii_lowercase().as_str() {
            "all" => {
                settings.show_selection = true;
                settings.show_seams = true;
                settings.show_pins = true;
                settings.show_tacks = true;
                settings.show_collision = true;
                settings.show_wireframe = true;
                settings.show_measurements = true;
            }
            "none" => {}
            "selection" | "selected" => settings.show_selection = true,
            "seams" | "seam" => settings.show_seams = true,
            "pins" | "pin" => settings.show_pins = true,
            "tacks" | "tack" => settings.show_tacks = true,
            "collision" | "collisions" => settings.show_collision = true,
            "wireframe" | "wire" => settings.show_wireframe = true,
            "measurements" | "readout" => settings.show_measurements = true,
            _ => {}
        }
    }
}

fn main() -> ExitCode {
    // The clap command tree is large enough to overflow the default main-thread
    // stack in debug builds on Windows, so run the CLI on a thread with an
    // explicit stack that is comfortable on every platform.
    let result = match std::thread::Builder::new()
        .name("muslin-main".to_owned())
        .stack_size(16 * 1024 * 1024)
        .spawn(run)
    {
        Ok(handle) => match handle.join() {
            Ok(result) => result,
            Err(_) => {
                eprintln!("error: muslin main thread panicked");
                return ExitCode::from(1);
            }
        },
        Err(err) => Err(anyhow::anyhow!("failed to start muslin main thread: {err}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse_args();
    let mut stdout = std::io::stdout().lock();
    match cli.command {
        Command::New(args) => {
            let summary = ops::create_template_file(
                args.template.into(),
                args.name.as_deref(),
                &args.output,
                args.force,
            )?;
            writeln!(
                stdout,
                "Created {} from template '{}'",
                args.output.display(),
                args.template
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::Open(args) => {
            let pattern = Pattern::load(&args.input)
                .with_context(|| format!("loading pattern {}", args.input.display()))?;
            let summary = pattern.summary()?;
            if args.json {
                writeln!(stdout, "{}", serde_json::to_string_pretty(&summary)?)?;
            } else {
                writeln!(stdout, "Opened {}", args.input.display())?;
                for line in ops::pattern_lines(&summary) {
                    writeln!(stdout, "{line}")?;
                }
            }
        }
        Command::Simulate(args) => {
            let pattern = Pattern::load(&args.input)
                .with_context(|| format!("loading pattern {}", args.input.display()))?;
            let config = args.sim_config().map_err(anyhow::Error::msg)?;
            config.validate()?;
            let process = muslin_core::MeshProcessOptions {
                decimate_triangles: args.decimate,
                remesh: args.remesh.into(),
                target_edge_mm: args.remesh_edge_mm,
            };
            let uv_method: muslin_core::UvMethod = args.uv_mode.into();
            let outputs = ops::SimOutputs {
                save_result: args.save_result.clone(),
                summary: args.summary.clone(),
                obj: args.obj.clone(),
                obj_retopo: args.obj_retopo.clone(),
                retopo_quads: args.retopo_quads,
                gltf: args.gltf.clone(),
                glb: args.glb.clone(),
                fbx: args.fbx.clone(),
                fbx_binary: args.fbx_binary.clone(),
                obj_options: muslin_core::ObjOptions {
                    uv_method,
                    process: process.clone(),
                    uv_edit: None,
                    mesh_state: muslin_core::MeshState::Draped,
                },
                gltf_options: muslin_core::GltfOptions {
                    include_uvs: true,
                    include_animation: true,
                    include_colors: true,
                    include_materials: true,
                    uv_method,
                    process,
                    uv_edit: None,
                    mesh_state: muslin_core::MeshState::Draped,
                },
                obj_frames: args.obj_frames.clone(),
                animation_cache: args.animation_cache.clone(),
                preview: args.preview.clone(),
                mesh_report: args.mesh_report.clone(),
                frame_stride: args.frames,
            };
            let (_result, report) = ops::simulate_pattern(&pattern, &config, &outputs)?;
            for line in ops::simulation_lines(&report) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::Export(args) => {
            let process = muslin_core::MeshProcessOptions {
                decimate_triangles: args.decimate,
                remesh: args.remesh.into(),
                target_edge_mm: args.remesh_edge_mm,
            };
            let uv_method: muslin_core::UvMethod = args.uv_mode.into();
            let mesh_state: muslin_core::MeshState = args.mesh_state.into();
            let request = ops::ExportRequest {
                obj: args.obj.clone(),
                obj_retopo: args.obj_retopo.clone(),
                retopo_quads: args.retopo_quads,
                gltf: args.gltf.clone(),
                glb: args.glb.clone(),
                fbx: args.fbx.clone(),
                fbx_binary: args.fbx_binary.clone(),
                obj_frames_dir: args.obj_frames_dir.clone(),
                frame_prefix: args.frame_prefix.clone(),
                animation_cache: args.animation_cache.clone(),
                mesh_report: args.mesh_report.clone(),
                obj_options: muslin_core::ObjOptions {
                    uv_method,
                    process: process.clone(),
                    uv_edit: None,
                    mesh_state,
                },
                gltf_options: muslin_core::GltfOptions {
                    include_uvs: !args.no_uvs,
                    include_animation: !args.no_animation,
                    include_colors: !args.no_colors,
                    include_materials: !args.no_materials,
                    uv_method,
                    process,
                    uv_edit: None,
                    mesh_state,
                },
            };
            let outcome = ops::export_result_file_with(&args.input, &request)?;
            if outcome.written.len() == 1 && outcome.written[0].0 == "OBJ" {
                writeln!(
                    stdout,
                    "Exported OBJ: {} ({} vertices, {} triangles, {} bytes)",
                    outcome.written[0].1, outcome.vertices, outcome.triangles, outcome.bytes
                )?;
            } else {
                writeln!(
                    stdout,
                    "Exported {} outputs ({} vertices, {} triangles, {} bytes)",
                    outcome.written.len(),
                    outcome.vertices,
                    outcome.triangles,
                    outcome.bytes
                )?;
                for (label, path, bytes) in &outcome.written {
                    writeln!(stdout, "  {label}: {path} ({bytes} bytes)")?;
                }
            }
        }
        Command::ImportMesh(args) => {
            let format = args.format.map(|format| match format {
                MeshOutputArg::Json => "json",
                MeshOutputArg::Obj => "obj",
                MeshOutputArg::Fbx => "fbx",
                MeshOutputArg::FbxBinary => "fbx-binary",
            });
            let outcome = ops::import_mesh_user_file(&args.input, args.output.as_deref(), format)?;
            let summary = ops::import_mesh_summary(&outcome.document);
            if args.json {
                let mut value = summary;
                if let Some(obj) = value.as_object_mut() {
                    obj.insert("output".to_owned(), serde_json::json!(outcome.output));
                    obj.insert(
                        "output_format".to_owned(),
                        serde_json::json!(outcome.format),
                    );
                    obj.insert("output_bytes".to_owned(), serde_json::json!(outcome.bytes));
                }
                writeln!(stdout, "{}", serde_json::to_string_pretty(&value)?)?;
            } else {
                let stats = &outcome.document.stats;
                writeln!(
                    stdout,
                    "Imported {}: {} vertices, {} triangles, {} groups, {} materials, UVs={}, normals={}",
                    args.input.display(),
                    stats.vertices,
                    stats.triangles,
                    stats.groups,
                    stats.materials,
                    stats.has_uvs,
                    stats.has_normals
                )?;
                if let (Some(output), Some(format), Some(bytes)) =
                    (&outcome.output, &outcome.format, outcome.bytes)
                {
                    writeln!(stdout, "  wrote {format}: {output} ({bytes} bytes)")?;
                }
            }
        }
        Command::Render(args) => {
            let outcome = ops::render_result_file(&args.input, &args.svg, args.width, args.height)?;
            writeln!(
                stdout,
                "Rendered SVG: {} ({} x {}, {} bytes)",
                args.svg.display(),
                outcome.width,
                outcome.height,
                outcome.bytes
            )?;
        }
        Command::Render3d(args) => {
            let mut camera = muslin_render::Camera {
                yaw_deg: args.yaw,
                pitch_deg: args.pitch,
                distance_m: args.distance,
                target_m: [0.0, args.target_y, 0.0],
                fov_deg: args.fov,
                orthographic: args.ortho,
            };
            if let Some(preset) = args.camera_preset {
                camera.apply_preset(preset.into());
            }
            let mut settings = muslin_render::RenderSettings {
                width: args.width,
                height: args.height,
                camera,
                show_avatar: !args.no_avatar,
                show_floor: !args.no_floor,
                lighting: args
                    .lighting
                    .map(Into::into)
                    .unwrap_or(muslin_render::LightingPreset::StudioSoftbox),
                background: args
                    .background
                    .map(Into::into)
                    .unwrap_or(muslin_render::BackgroundStyle::Studio),
                floor_style: if args.no_floor {
                    muslin_render::FloorStyle::None
                } else {
                    args.floor_style
                        .map(Into::into)
                        .unwrap_or(muslin_render::FloorStyle::Grid)
                },
                fabric: args.fabric.map(Into::into),
                fit_to_garment: args.fit,
                selected_piece: args.selected_piece,
                ..muslin_render::RenderSettings::default()
            };
            if let Some(list) = &args.overlay {
                apply_overlay_list(&mut settings, list);
            }
            if args.turntable > 0 {
                let dir = args.turntable_dir.clone().unwrap_or_else(|| {
                    args.png
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .map(|p| p.join("turntable"))
                        .unwrap_or_else(|| PathBuf::from("turntable"))
                });
                let outcome = ops::render_3d_turntable_file(
                    &args.input,
                    Some(&args.png),
                    &dir,
                    &args.turntable_prefix,
                    args.turntable,
                    &settings,
                )?;
                writeln!(
                    stdout,
                    "Rendered {} turntable frames to {} ({} bytes total, adapter: {})",
                    outcome.frames,
                    outcome.dir.display(),
                    outcome.bytes,
                    outcome.adapter
                )?;
            } else {
                let outcome = ops::render_3d_result_file(&args.input, &args.png, &settings)?;
                writeln!(
                    stdout,
                    "Rendered PNG: {} ({} x {}, {} bytes, adapter: {})",
                    args.png.display(),
                    outcome.width,
                    outcome.height,
                    outcome.bytes,
                    outcome.adapter
                )?;
            }
        }
        Command::Design(args) => {
            let draft = ops::load_design_draft(
                args.prompt.as_deref(),
                args.sketch.as_deref(),
                args.spec.as_deref(),
                args.target_mm,
                args.no_back,
            )?;
            if args.json {
                writeln!(stdout, "{}", serde_json::to_string_pretty(&draft)?)?;
            } else {
                for line in draft.review_lines() {
                    writeln!(stdout, "{line}")?;
                }
            }
            if args.accept {
                let output = args
                    .output
                    .clone()
                    .unwrap_or_else(|| PathBuf::from("design.muslin"));
                let bytes = ops::save_pattern_file(&draft.pattern, &output, args.force)?;
                if !args.json {
                    writeln!(
                        stdout,
                        "Accepted and saved validated pattern: {} ({} bytes, {} pieces, {} sewing relations)",
                        output.display(),
                        bytes,
                        draft.pattern.pieces.len(),
                        draft.pattern.sewing.len()
                    )?;
                }
            } else if !args.json {
                writeln!(
                    stdout,
                    "Preview only: draft not saved and nothing simulated. Re-run with --accept [-o FILE] to write the validated pattern."
                )?;
            }
        }
        Command::Sketch(args) => {
            let draft = ops::load_design_draft(
                None,
                Some(&args.input),
                None,
                args.target_mm,
                args.no_back,
            )?;
            if args.json {
                writeln!(stdout, "{}", serde_json::to_string_pretty(&draft)?)?;
            } else {
                for line in draft.review_lines() {
                    writeln!(stdout, "{line}")?;
                }
            }
            if args.accept {
                let output = args
                    .output
                    .clone()
                    .unwrap_or_else(|| PathBuf::from("sketch.muslin"));
                let bytes = ops::save_pattern_file(&draft.pattern, &output, args.force)?;
                if !args.json {
                    writeln!(
                        stdout,
                        "Accepted and saved validated sketch pattern: {} ({} bytes, {} pieces, {} sewing relations)",
                        output.display(),
                        bytes,
                        draft.pattern.pieces.len(),
                        draft.pattern.sewing.len()
                    )?;
                }
            } else if !args.json {
                writeln!(
                    stdout,
                    "Preview only: draft not saved. Re-run with --accept [-o FILE] to write the validated pattern."
                )?;
            }
        }
        Command::SewingProposal(args) => {
            let mut pattern = Pattern::load(&args.input)
                .with_context(|| format!("loading pattern {}", args.input.display()))?;
            let tolerance = args
                .tolerance
                .unwrap_or(muslin_core::sewing::DEFAULT_TOLERANCE_PERCENT);
            let plan = muslin_core::propose_sewing_with_tolerance(&pattern, tolerance);
            if let Some(report) = &args.report {
                ops::write_pretty_json(report, &plan)?;
            }
            let mut added = 0usize;
            if args.apply {
                added = muslin_core::apply_sewing_plan(&mut pattern, &plan)?;
                let destination = args.output.as_deref().unwrap_or(&args.input);
                pattern
                    .save(destination)
                    .with_context(|| format!("writing pattern to {}", destination.display()))?;
            }
            if args.json {
                writeln!(stdout, "{}", serde_json::to_string_pretty(&plan)?)?;
                if args.apply {
                    eprintln!(
                        "Applied {} new sewing relation(s) to {}",
                        added,
                        args.output.as_deref().unwrap_or(&args.input).display()
                    );
                }
            } else {
                for line in ops::sewing_plan_lines(&plan) {
                    writeln!(stdout, "{line}")?;
                }
                if args.apply {
                    writeln!(
                        stdout,
                        "Applied {} new sewing relation(s) to {} ({} total)",
                        added,
                        args.output.as_deref().unwrap_or(&args.input).display(),
                        pattern.sewing.len()
                    )?;
                } else {
                    writeln!(
                        stdout,
                        "Preview only: pass --apply to add these sewing relations to the pattern."
                    )?;
                }
            }
        }
        Command::DesignToMesh(args) => {
            let draft = ops::load_design_draft(
                args.prompt.as_deref(),
                args.sketch.as_deref(),
                args.spec.as_deref(),
                args.target_mm,
                args.no_back,
            )?;
            for line in draft.review_lines() {
                writeln!(stdout, "{line}")?;
            }
            if !args.accept {
                writeln!(
                    stdout,
                    "Preview only: nothing simulated and no files written. Re-run with --accept to run the try-on loop and export glTF, GLB, OBJ, and retopo OBJ."
                )?;
                return Ok(());
            }
            let mut options = muslin_core::DesignFlowOptions {
                max_iterations: args.fit_iterations,
                ..muslin_core::DesignFlowOptions::default()
            };
            if let Some(value) = args.steps {
                options.sim.steps = value;
            }
            if let Some(value) = args.spacing {
                options.sim.spacing_mm = value;
            }
            if let Some(value) = args.substeps {
                options.sim.substeps = value;
            }
            if let Some(value) = args.solver_iterations {
                options.sim.iterations = value;
            }
            options.sim.body_size = args.body_size.into();
            options.sim.body_pose = args.body_pose.into();
            options.frame_stride = args.frames;
            let (_flow, report, report_path) =
                ops::run_design_to_mesh(draft, &options, &args.out_dir, args.force)?;
            let fit_report = &report.fit_report;
            for iteration in &fit_report.iterations {
                let marker = if iteration.selected_as_best {
                    " *selected"
                } else {
                    ""
                };
                writeln!(
                    stdout,
                    "Iteration {} ({}): ease {:.0} mm, length x{:.2} -> fit score {:.1}/100, strain {:.2}%, penetration {}, collisions {}, coverage {:.0}%{}",
                    iteration.iteration,
                    iteration.label,
                    iteration.ease_mm,
                    iteration.length_scale,
                    iteration.metrics.fit_score,
                    iteration.metrics.strain_mean * 100.0,
                    iteration.metrics.body_penetration_count,
                    iteration.metrics.cloth_collision_pair_count,
                    iteration.metrics.silhouette_coverage * 100.0,
                    marker
                )?;
                if let Some(adjustment) = &iteration.adjustment {
                    writeln!(stdout, "  adjustment: {}", adjustment.reason)?;
                }
                writeln!(stdout, "  run {:.1} ms", iteration.run_ms)?;
            }
            writeln!(
                stdout,
                "Selected iteration {}: fit score {:.1}/100 ({}), decision: {}",
                fit_report.best_iteration,
                fit_report.best_fit_score,
                if fit_report.best_fit_ok {
                    "within target"
                } else {
                    "best available"
                },
                fit_report.decision
            )?;
            for output in &report.outputs {
                writeln!(
                    stdout,
                    "  {}: {} ({} bytes)",
                    output.label, output.path, output.bytes
                )?;
            }
            writeln!(
                stdout,
                "Report: {} | timings: fitting {:.1} ms, simulation {:.1} ms, export {:.1} ms, total {:.1} ms",
                report_path.display(),
                report.timings_ms.fitting,
                report.timings_ms.simulation,
                report.timings_ms.export,
                report.timings_ms.total
            )?;
        }
        Command::Generate(args) => {
            if args.prompt.is_none() && args.spec.is_none() {
                bail!("provide a garment prompt or --spec <file>");
            }
            let input = if let Some(prompt) = args.prompt {
                ops::GenerateInput::Prompt(prompt)
            } else {
                ops::GenerateInput::Spec(args.spec.expect("validated above"))
            };
            let options = ops::build_generate_options(&args.pipeline)?;
            let (report, report_path) =
                ops::run_generate(input, &options, &args.pipeline.out_dir, args.pipeline.force)?;
            if args.pipeline.json {
                writeln!(stdout, "{}", serde_json::to_string_pretty(&report)?)?;
                eprintln!("Report written to {}", report_path.display());
            } else {
                for line in ops::generate_report_lines(&report) {
                    writeln!(stdout, "{line}")?;
                }
                writeln!(stdout, "Report: {}", report_path.display())?;
            }
        }
        Command::GenerateSketch(args) => {
            let sketch_options = muslin_core::SketchOptions {
                target_mm: args
                    .target_mm
                    .unwrap_or(muslin_core::sketch::DEFAULT_TARGET_MM),
                propose_back: !args.no_back,
                ..muslin_core::SketchOptions::default()
            };
            let input = ops::GenerateInput::Sketch {
                path: args.input.clone(),
                options: sketch_options,
            };
            let options = ops::build_generate_options(&args.pipeline)?;
            let (report, report_path) =
                ops::run_generate(input, &options, &args.pipeline.out_dir, args.pipeline.force)?;
            if args.pipeline.json {
                writeln!(stdout, "{}", serde_json::to_string_pretty(&report)?)?;
                eprintln!("Report written to {}", report_path.display());
            } else {
                for line in ops::generate_report_lines(&report) {
                    writeln!(stdout, "{line}")?;
                }
                writeln!(stdout, "Report: {}", report_path.display())?;
            }
        }
        Command::AddPiece(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::templates::add_rectangular_panel(
                    pattern,
                    &args.id,
                    args.name.as_deref(),
                    args.width,
                    args.height,
                    args.x,
                    args.y,
                )
            })?;
            writeln!(stdout, "Added piece '{}'", args.id)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::RenamePiece(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::rename_piece(pattern, &args.piece, &args.name)
            })?;
            writeln!(stdout, "Renamed piece '{}' to '{}'", args.piece, args.name)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::DuplicatePiece(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::duplicate_piece(pattern, &args.piece, &args.id, &args.name)
            })?;
            writeln!(
                stdout,
                "Duplicated piece '{}' as '{}' named '{}'",
                args.piece, args.id, args.name
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::MirrorPiece(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::mirror_piece(pattern, &args.piece)
            })?;
            writeln!(
                stdout,
                "Mirrored piece '{}' across its vertical centre line",
                args.piece
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::GradeSet(args) => {
            let base: muslin_core::GradeSize = args.base.into();
            let sizes: Vec<muslin_core::GradeSize> = match &args.sizes {
                Some(text) => text
                    .split(',')
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                    .map(|part| part.parse::<muslin_core::GradeSize>())
                    .collect::<muslin_core::Result<Vec<_>>>()?,
                None => muslin_core::GradeSize::ALL.to_vec(),
            };
            if sizes.is_empty() {
                bail!("grade-set needs at least one size");
            }
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::grade_set(pattern, base, &sizes, args.spacing)
            })?;
            writeln!(
                stdout,
                "Graded set from {} for {} sizes in one edit: {} pieces",
                base.label(),
                sizes.len(),
                summary.piece_count
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::SetPoint(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::set_outline_point(
                    pattern,
                    &args.piece,
                    args.segment.as_deref(),
                    args.field.into(),
                    muslin_core::Vec2::new(args.x, args.y),
                )
            })?;
            writeln!(stdout, "Moved point on piece '{}'", args.piece)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::AddPoint(args) => {
            let mut new_id = String::new();
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                new_id = muslin_core::add_point(pattern, &args.piece, &args.segment, args.t)?;
                Ok(())
            })?;
            writeln!(
                stdout,
                "Added point on piece '{}' segment '{}' as '{}'",
                args.piece, args.segment, new_id
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::RemovePoint(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::remove_point(pattern, &args.piece, &args.segment)
            })?;
            writeln!(
                stdout,
                "Removed point at end of segment '{}' on piece '{}'",
                args.segment, args.piece
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::SetSegment(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::set_segment_kind(pattern, &args.piece, &args.segment, args.kind.into())
            })?;
            writeln!(
                stdout,
                "Set segment '{}' on piece '{}' to {:?}",
                args.segment, args.piece, args.kind
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::AddSeam(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::add_seam(
                    pattern,
                    &args.piece,
                    &args.id,
                    args.name.as_deref().unwrap_or(&args.id),
                    args.segments.clone(),
                )
            })?;
            writeln!(stdout, "Added seam '{}' on piece '{}'", args.id, args.piece)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::AddInternalLine(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::add_internal_line(
                    pattern,
                    &args.piece,
                    &args.id,
                    args.name.as_deref().unwrap_or(&args.id),
                    args.kind.into(),
                    muslin_core::Vec2::new(args.x1, args.y1),
                    muslin_core::Vec2::new(args.x2, args.y2),
                )
            })?;
            writeln!(
                stdout,
                "Added internal line '{}' on piece '{}'",
                args.id, args.piece
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::AddDart(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::add_dart(
                    pattern,
                    &args.piece,
                    &args.id,
                    args.name.as_deref().unwrap_or(&args.id),
                    muslin_core::Vec2::new(args.apex.0, args.apex.1),
                    muslin_core::Vec2::new(args.leg_a.0, args.leg_a.1),
                    muslin_core::Vec2::new(args.leg_b.0, args.leg_b.1),
                )
            })?;
            writeln!(stdout, "Added dart '{}' on piece '{}'", args.id, args.piece)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::SetDart(args) => {
            if args.apex.is_none()
                && args.leg_a.is_none()
                && args.leg_b.is_none()
                && args.intake.is_none()
            {
                bail!("set-dart needs at least one of --apex, --leg-a, --leg-b, or --intake");
            }
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::update_dart(
                    pattern,
                    &args.piece,
                    &args.id,
                    args.apex.map(|p| muslin_core::Vec2::new(p.0, p.1)),
                    args.leg_a.map(|p| muslin_core::Vec2::new(p.0, p.1)),
                    args.leg_b.map(|p| muslin_core::Vec2::new(p.0, p.1)),
                )?;
                if let Some(intake) = args.intake {
                    muslin_core::set_dart_intake(pattern, &args.piece, &args.id, intake)?;
                }
                Ok(())
            })?;
            writeln!(
                stdout,
                "Updated dart '{}' on piece '{}'",
                args.id, args.piece
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::RotateDart(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::rotate_dart(pattern, &args.piece, &args.id, args.degrees)
            })?;
            writeln!(
                stdout,
                "Rotated dart '{}' on piece '{}' by {} degrees",
                args.id, args.piece, args.degrees
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::TransferDart(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::transfer_dart(
                    pattern,
                    &args.piece,
                    &args.id,
                    muslin_core::Vec2::new(args.apex.0, args.apex.1),
                    muslin_core::Vec2::new(args.at.0, args.at.1),
                )
            })?;
            writeln!(
                stdout,
                "Transferred dart '{}' on piece '{}'",
                args.id, args.piece
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::MoveDart(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::move_dart(pattern, &args.piece, &args.id, args.dx, args.dy)
            })?;
            writeln!(
                stdout,
                "Moved dart '{}' on piece '{}' by ({}, {}) mm",
                args.id, args.piece, args.dx, args.dy
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::ResizeDart(args) => {
            if args.intake.is_none() && args.length.is_none() {
                bail!("resize-dart needs --intake, --length, or both");
            }
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::resize_dart(pattern, &args.piece, &args.id, args.intake, args.length)
            })?;
            writeln!(
                stdout,
                "Resized dart '{}' on piece '{}'",
                args.id, args.piece
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::RemoveDart(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::remove_dart(pattern, &args.piece, &args.id)
            })?;
            writeln!(
                stdout,
                "Removed dart '{}' on piece '{}'",
                args.id, args.piece
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::AddSewing(args) => {
            let relation = muslin_core::SewingRelation {
                id: args.id.clone(),
                name: args.name.clone().unwrap_or_else(|| args.id.clone()),
                a: muslin_core::SeamRef {
                    piece: args.piece_a.clone(),
                    seam: args.seam_a.clone(),
                },
                b: muslin_core::SeamRef {
                    piece: args.piece_b.clone(),
                    seam: args.seam_b.clone(),
                },
                reverse_b: args.reverse_b,
                ease: None,
                stage: args.stage,
                start_step: args.start_step,
                release_step: args.release_step,
            };
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::add_sewing(pattern, relation.clone()).map(|_| ())
            })?;
            writeln!(
                stdout,
                "Added sewing '{}': {}.{} -> {}.{} (stage {})",
                args.id, args.piece_a, args.seam_a, args.piece_b, args.seam_b, args.stage
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::SetSewingStage(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::set_sewing_stage(pattern, &args.id, args.stage)
            })?;
            writeln!(stdout, "Set sewing '{}' to stage {}", args.id, args.stage)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::SetSewingTiming(args) => {
            if !args.clear && args.start_step.is_none() && args.release_step.is_none() {
                bail!("set-sewing-timing needs --start-step, --release-step, or --clear");
            }
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                if args.clear {
                    return muslin_core::set_sewing_timing(pattern, &args.id, None, None);
                }
                let relation = pattern
                    .sewing
                    .iter()
                    .find(|relation| relation.id == args.id)
                    .ok_or_else(|| {
                        muslin_core::MuslinError::InvalidPattern(format!(
                            "sewing relation '{}' not found",
                            args.id
                        ))
                    })?;
                let start = if args.start_step.is_some() {
                    args.start_step
                } else {
                    relation.start_step
                };
                let release = if args.release_step.is_some() {
                    args.release_step
                } else {
                    relation.release_step
                };
                muslin_core::set_sewing_timing(pattern, &args.id, start, release)
            })?;
            writeln!(stdout, "Updated sewing timing for '{}'", args.id)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::SetPinRelease(args) => {
            if !args.clear && args.release_step.is_none() {
                bail!("set-pin-release needs --release-step N or --clear");
            }
            let release = if args.clear { None } else { args.release_step };
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::set_pin_release(pattern, &args.id, release)
            })?;
            match release {
                Some(step) => {
                    writeln!(stdout, "Set pin '{}' to release at step {}", args.id, step)?
                }
                None => writeln!(stdout, "Cleared release timing for pin '{}'", args.id)?,
            }
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::SetTackRelease(args) => {
            if !args.clear && args.release_step.is_none() {
                bail!("set-tack-release needs --release-step N or --clear");
            }
            let release = if args.clear { None } else { args.release_step };
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::set_tack_release(pattern, &args.id, release)
            })?;
            match release {
                Some(step) => {
                    writeln!(stdout, "Set tack '{}' to release at step {}", args.id, step)?
                }
                None => writeln!(stdout, "Cleared release timing for tack '{}'", args.id)?,
            }
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::AutoFit(args) => {
            let pattern = Pattern::load(&args.input)
                .with_context(|| format!("loading pattern {}", args.input.display()))?;
            let mut options = muslin_core::AutoFitOptions {
                max_iterations: args.max_iterations,
                ..muslin_core::AutoFitOptions::default()
            };
            if let Some(value) = args.steps {
                options.sim.steps = value;
            }
            if let Some(value) = args.spacing {
                options.sim.spacing_mm = value;
            }
            if let Some(value) = args.substeps {
                options.sim.substeps = value;
            }
            if let Some(value) = args.iterations {
                options.sim.iterations = value;
            }
            if let Some(fabric) = args.fabric {
                options.sim.apply_fabric(fabric.into());
            }
            options.sim.body_size = args.body_size.into();
            options.sim.body_pose = args.body_pose.into();
            let outcome = muslin_core::auto_fit_pattern(&pattern, &options)?;
            let destination = args.output.as_deref().unwrap_or(&args.input);
            outcome.pattern.save(destination)?;
            if let Some(path) = &args.result {
                outcome.result.save(path)?;
            }
            if let Some(path) = &args.report {
                ops::write_pretty_json(path, &outcome.fit_report)?;
            }
            if args.json {
                writeln!(
                    stdout,
                    "{}",
                    serde_json::to_string_pretty(&outcome.fit_report)?
                )?;
            } else {
                for iteration in &outcome.fit_report.iterations {
                    let marker = if iteration.selected_as_best {
                        " *selected"
                    } else {
                        ""
                    };
                    writeln!(
                        stdout,
                        "Iteration {} ({}): ease {:.0} mm, length x{:.2} -> fit score {:.1}/100, strain {:.2}%, penetration {}, collisions {}, coverage {:.0}%{}",
                        iteration.iteration,
                        iteration.label,
                        iteration.ease_mm,
                        iteration.length_scale,
                        iteration.metrics.fit_score,
                        iteration.metrics.strain_mean * 100.0,
                        iteration.metrics.body_penetration_count,
                        iteration.metrics.cloth_collision_pair_count,
                        iteration.metrics.silhouette_coverage * 100.0,
                        marker
                    )?;
                    if let Some(adjustment) = &iteration.adjustment {
                        writeln!(stdout, "  adjustment: {}", adjustment.reason)?;
                    }
                }
                writeln!(
                    stdout,
                    "Selected iteration {}: fit score {:.1}/100 ({}), decision: {}",
                    outcome.fit_report.best_iteration,
                    outcome.fit_report.best_fit_score,
                    if outcome.fit_report.best_fit_ok {
                        "within target"
                    } else {
                        "best available"
                    },
                    outcome.fit_report.decision
                )?;
                writeln!(stdout, "Pattern: {}", destination.display())?;
                if let Some(path) = &args.result {
                    writeln!(stdout, "Result: {}", path.display())?;
                }
                if let Some(path) = &args.report {
                    writeln!(stdout, "Fit report: {}", path.display())?;
                }
            }
        }
        Command::RemovePiece(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::remove_piece(pattern, &args.piece)
            })?;
            writeln!(stdout, "Removed piece '{}'", args.piece)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::RemoveSeam(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::remove_seam(pattern, &args.piece, &args.seam)
            })?;
            writeln!(
                stdout,
                "Removed seam '{}' from piece '{}'",
                args.seam, args.piece
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::RemoveSewing(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::remove_sewing(pattern, &args.id)
            })?;
            writeln!(stdout, "Removed sewing '{}'", args.id)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::Validate(args) => {
            let pattern = Pattern::load_lenient(&args.input)
                .with_context(|| format!("reading pattern {}", args.input.display()))?;
            let issues = muslin_core::validation_issues(&pattern);
            if args.json {
                writeln!(stdout, "{}", serde_json::to_string_pretty(&issues)?)?;
            } else if issues.is_empty() {
                writeln!(stdout, "Valid pattern: {}", args.input.display())?;
            } else {
                writeln!(
                    stdout,
                    "{} validation issue(s) in {}:",
                    issues.len(),
                    args.input.display()
                )?;
                for issue in &issues {
                    let piece = issue.piece_id.as_deref().unwrap_or("-");
                    let segment = issue.segment_id.as_deref().unwrap_or("-");
                    writeln!(
                        stdout,
                        "  piece={piece} segment={segment}: {}",
                        issue.message
                    )?;
                }
            }
            if !issues.is_empty() {
                bail!("pattern has {} validation issue(s)", issues.len());
            }
        }
        Command::Library(args) => {
            let default_dir = muslin_core::default_library_dir();
            match args.command {
                cli::LibraryCommand::List(list) => {
                    let dir = list.dir.as_deref().unwrap_or(&default_dir);
                    let entries = muslin_core::list_library(dir)?;
                    if list.json {
                        writeln!(stdout, "{}", serde_json::to_string_pretty(&entries)?)?;
                    } else if entries.is_empty() {
                        writeln!(stdout, "Library is empty: {}", dir.display())?;
                    } else {
                        writeln!(stdout, "{} pattern(s) in {}:", entries.len(), dir.display())?;
                        for entry in &entries {
                            writeln!(
                                stdout,
                                "  {}  \"{}\"  {} pieces  {} sewing  {} bytes",
                                entry.file,
                                entry.name,
                                entry.piece_count,
                                entry.sewing_count,
                                entry.bytes
                            )?;
                        }
                    }
                }
                cli::LibraryCommand::Save(save) => {
                    let dir = save.dir.as_deref().unwrap_or(&default_dir);
                    let pattern = Pattern::load(&save.input)
                        .with_context(|| format!("loading pattern {}", save.input.display()))?;
                    let entry = muslin_core::save_to_library(
                        &pattern,
                        dir,
                        save.name.as_deref(),
                        save.force,
                    )?;
                    writeln!(
                        stdout,
                        "Saved library pattern '{}' to {} ({} bytes)",
                        entry.name, entry.path, entry.bytes
                    )?;
                }
                cli::LibraryCommand::Open(open) => {
                    let dir = open.dir.as_deref().unwrap_or(&default_dir);
                    let pattern = muslin_core::load_from_library(dir, &open.name)?;
                    if let Some(output) = &open.output {
                        pattern.save(output)?;
                        writeln!(
                            stdout,
                            "Opened library pattern '{}' and wrote {}",
                            pattern.name,
                            output.display()
                        )?;
                    } else {
                        writeln!(stdout, "Opened library pattern '{}'", pattern.name)?;
                    }
                    let summary = pattern.summary()?;
                    for line in ops::pattern_lines(&summary) {
                        writeln!(stdout, "{line}")?;
                    }
                }
                cli::LibraryCommand::Remove(remove) => {
                    let dir = remove.dir.as_deref().unwrap_or(&default_dir);
                    let path = muslin_core::remove_from_library(dir, &remove.name)?;
                    writeln!(stdout, "Removed library pattern {}", path.display())?;
                }
            }
        }
        Command::RemoveInternalLine(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::remove_internal_line(pattern, &args.piece, &args.line)
            })?;
            writeln!(
                stdout,
                "Removed internal line '{}' from piece '{}'",
                args.line, args.piece
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::SetLayer(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::set_piece_layer(pattern, &args.piece, args.layer)
            })?;
            writeln!(stdout, "Set piece '{}' to layer {}", args.piece, args.layer)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::AddTack(args) => {
            let target = if let Some((x, y)) = args.target_point {
                muslin_core::TackTarget::Point {
                    piece: args.target_piece.clone(),
                    at: muslin_core::Vec2::new(x, y),
                }
            } else if let (Some((x1, y1)), Some((x2, y2))) = (args.line_start, args.line_end) {
                muslin_core::TackTarget::Line {
                    piece: args.target_piece.clone(),
                    start: muslin_core::Vec2::new(x1, y1),
                    end: muslin_core::Vec2::new(x2, y2),
                }
            } else if args.target_segment.is_some() || args.target_seam.is_some() {
                muslin_core::TackTarget::Edge {
                    piece: args.target_piece.clone(),
                    segment: args.target_segment.clone(),
                    seam: args.target_seam.clone(),
                }
            } else {
                bail!(
                    "add-tack needs --target-point x,y, --target-segment id, --target-seam id, or both --line-start x,y and --line-end x,y"
                );
            };
            let tack = muslin_core::Tack {
                id: args.id.clone(),
                name: args.name.clone().unwrap_or_else(|| args.id.clone()),
                piece_a: args.piece.clone(),
                at_a: muslin_core::Vec2::new(args.at.0, args.at.1),
                target,
                release_step: None,
            };
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::add_tack(pattern, tack.clone()).map(|_| ())
            })?;
            writeln!(stdout, "Added tack '{}'", args.id)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::RemoveTack(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::remove_tack(pattern, &args.id)
            })?;
            writeln!(stdout, "Removed tack '{}'", args.id)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::AddPleat(args) => {
            let pleat = muslin_core::Pleat {
                id: args.id.clone(),
                name: args.name.clone().unwrap_or_else(|| args.id.clone()),
                piece: args.piece.clone(),
                start: muslin_core::Vec2::new(args.start.0, args.start.1),
                end: muslin_core::Vec2::new(args.end.0, args.end.1),
                width_mm: args.width,
                depth_mm: args.depth,
                kind: args.kind.into(),
                count: args.count,
                spacing_mm: args.spacing,
                fold_direction: args.fold_direction,
            };
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::add_pleat(pattern, pleat.clone()).map(|_| ())
            })?;
            writeln!(stdout, "Added pleat '{}'", args.id)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::RemovePleat(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::remove_pleat(pattern, &args.id)
            })?;
            writeln!(stdout, "Removed pleat '{}'", args.id)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::MovePleat(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::move_pleat(pattern, &args.id, args.dx, args.dy)
            })?;
            writeln!(
                stdout,
                "Moved pleat '{}' by ({}, {}) mm",
                args.id, args.dx, args.dy
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::ResizePleat(args) => {
            if args.width.is_none() && args.depth.is_none() {
                bail!("resize-pleat needs --width, --depth, or both");
            }
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::resize_pleat(pattern, &args.id, args.width, args.depth)
            })?;
            writeln!(stdout, "Resized pleat '{}'", args.id)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::SetPleatSpacing(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::set_pleat_spacing(pattern, &args.id, args.spacing)
            })?;
            writeln!(
                stdout,
                "Set pleat '{}' spacing to {} mm",
                args.id, args.spacing
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::SetPleatFold(args) => {
            if args.kind.is_none() && args.fold_direction.is_none() {
                bail!("set-pleat-fold needs --kind, --fold-direction, or both");
            }
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                let existing = pattern
                    .pleats
                    .iter()
                    .find(|pleat| pleat.id == args.id)
                    .ok_or_else(|| {
                        muslin_core::MuslinError::InvalidPattern(format!(
                            "pleat '{}' not found",
                            args.id
                        ))
                    })?;
                let kind = args.kind.map(Into::into).unwrap_or(existing.kind);
                let fold_direction = args.fold_direction.unwrap_or(existing.fold_direction);
                muslin_core::set_pleat_fold(pattern, &args.id, kind, fold_direction)
            })?;
            writeln!(stdout, "Updated pleat '{}' fold", args.id)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::AddTrim(args) => {
            let attachment = match (&args.seam, &args.line) {
                (Some(seam), None) => muslin_core::TrimAttachment::Seam { seam: seam.clone() },
                (None, Some(line)) => {
                    muslin_core::TrimAttachment::InternalLine { line: line.clone() }
                }
                _ => bail!("add-trim needs exactly one of --seam or --line"),
            };
            let trim = muslin_core::Trim {
                id: args.id.clone(),
                name: args.name.clone().unwrap_or_else(|| args.id.clone()),
                piece: args.piece.clone(),
                kind: args.kind.into(),
                attachment,
                spacing_mm: args.spacing,
                size_mm: args.size,
                offset_mm: args.offset,
                start_mm: args.start,
                material: args.material.into(),
                buttonhole: None,
                fastened: true,
                open_fraction: 0.0,
            };
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::add_trim(pattern, trim.clone()).map(|_| ())
            })?;
            writeln!(
                stdout,
                "Added {} trim '{}' on piece '{}'",
                muslin_core::TrimKind::from(args.kind),
                args.id,
                args.piece
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::ListTrims(args) => {
            let pattern = Pattern::load(&args.input)
                .with_context(|| format!("loading pattern {}", args.input.display()))?;
            let trims: Vec<&muslin_core::Trim> = pattern
                .trims
                .iter()
                .filter(|trim| {
                    args.piece
                        .as_deref()
                        .is_none_or(|piece| trim.piece == piece)
                })
                .collect();
            if args.json {
                writeln!(stdout, "{}", serde_json::to_string_pretty(&trims)?)?;
            } else {
                writeln!(stdout, "{} trim(s)", trims.len())?;
                for trim in trims {
                    let edge = match &trim.attachment {
                        muslin_core::TrimAttachment::Seam { seam } => format!("seam:{seam}"),
                        muslin_core::TrimAttachment::InternalLine { line } => {
                            format!("line:{line}")
                        }
                    };
                    writeln!(
                        stdout,
                        "  {} [{}] piece={} edge={} spacing={:.1} mm size={:.1} mm offset={:.1} mm start={:.1} mm material={}",
                        trim.id,
                        trim.kind,
                        trim.piece,
                        edge,
                        trim.spacing_mm,
                        trim.size_mm,
                        trim.offset_mm,
                        trim.start_mm,
                        trim.material
                    )?;
                }
            }
        }
        Command::RemoveTrim(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::remove_trim(pattern, &args.id)
            })?;
            writeln!(stdout, "Removed trim '{}'", args.id)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::MoveTrim(args) => {
            if args.offset.is_none()
                && args.start.is_none()
                && args.spacing.is_none()
                && args.size.is_none()
                && args.material.is_none()
            {
                bail!("move-trim needs at least one of --offset, --start, --spacing, --size, or --material");
            }
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                let mut trim = pattern
                    .trims
                    .iter()
                    .find(|trim| trim.id == args.id)
                    .cloned()
                    .ok_or_else(|| {
                        muslin_core::MuslinError::InvalidPattern(format!(
                            "trim '{}' not found",
                            args.id
                        ))
                    })?;
                if let Some(offset) = args.offset {
                    trim.offset_mm = offset;
                }
                if let Some(start) = args.start {
                    trim.start_mm = start;
                }
                if let Some(spacing) = args.spacing {
                    trim.spacing_mm = spacing;
                }
                if let Some(size) = args.size {
                    trim.size_mm = size;
                }
                if let Some(material) = args.material {
                    trim.material = material.into();
                }
                muslin_core::set_trim(pattern, trim)
            })?;
            writeln!(stdout, "Moved trim '{}'", args.id)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::AddButtonhole(args) => {
            let hole = muslin_core::Buttonhole {
                id: args.id.clone(),
                name: args.name.clone().unwrap_or_else(|| args.id.clone()),
                piece: args.piece.clone(),
                at: muslin_core::Vec2::new(args.x, args.y),
                angle_deg: args.angle,
                length_mm: args.length,
            };
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::add_buttonhole(pattern, hole.clone()).map(|_| ())
            })?;
            writeln!(
                stdout,
                "Added buttonhole '{}' on piece '{}'",
                args.id, args.piece
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::ListButtonholes(args) => {
            let pattern = Pattern::load(&args.input)
                .with_context(|| format!("loading pattern {}", args.input.display()))?;
            let holes: Vec<&muslin_core::Buttonhole> = pattern
                .buttonholes
                .iter()
                .filter(|hole| {
                    args.piece
                        .as_deref()
                        .is_none_or(|piece| hole.piece == piece)
                })
                .collect();
            if args.json {
                writeln!(stdout, "{}", serde_json::to_string_pretty(&holes)?)?;
            } else {
                writeln!(stdout, "{} buttonhole(s)", holes.len())?;
                for hole in holes {
                    let linked = pattern
                        .trims
                        .iter()
                        .find(|trim| trim.buttonhole.as_deref() == Some(hole.id.as_str()));
                    let button = match linked {
                        Some(trim) => format!(" button={} fastened={}", trim.id, trim.fastened),
                        None => String::new(),
                    };
                    writeln!(
                        stdout,
                        "  {} piece={} at=({:.1}, {:.1}) angle={:.1} deg length={:.1} mm{}",
                        hole.id,
                        hole.piece,
                        hole.at.x,
                        hole.at.y,
                        hole.angle_deg,
                        hole.length_mm,
                        button
                    )?;
                }
                for trim in pattern
                    .trims
                    .iter()
                    .filter(|t| t.kind == muslin_core::TrimKind::Zipper)
                {
                    writeln!(
                        stdout,
                        "  zipper {} piece={} open_fraction={:.2}",
                        trim.id, trim.piece, trim.open_fraction
                    )?;
                }
            }
        }
        Command::RemoveButtonhole(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::remove_buttonhole(pattern, &args.id)
            })?;
            writeln!(stdout, "Removed buttonhole '{}'", args.id)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::FastenButton(args) => {
            let updated = std::cell::RefCell::new(None);
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                let trim =
                    muslin_core::fasten_button(pattern, &args.trim, Some(&args.buttonhole), true)?;
                *updated.borrow_mut() = Some(trim);
                Ok(())
            })?;
            writeln!(
                stdout,
                "Fastened button '{}' through buttonhole '{}'",
                args.trim, args.buttonhole
            )?;
            let _ = updated;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::UnfastenButton(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::fasten_button(pattern, &args.trim, None, false).map(|_| ())
            })?;
            writeln!(stdout, "Unfastened button '{}'", args.trim)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::SetZipper(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::set_zipper_open(pattern, &args.trim, args.open).map(|_| ())
            })?;
            writeln!(
                stdout,
                "Set zipper '{}' open fraction to {:.2}",
                args.trim, args.open
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::SewBlock(args) => {
            let mut created = Vec::new();
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                created = muslin_core::sew_block(pattern, &args.piece, args.target.as_deref())?;
                Ok(())
            })?;
            writeln!(
                stdout,
                "Sewed block '{}' with {} relation(s): {}",
                args.piece,
                created.len(),
                created.join(", ")
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::UnsewBlock(args) => {
            let mut removed = Vec::new();
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                removed = muslin_core::unsew_block(pattern, &args.piece)?;
                Ok(())
            })?;
            writeln!(
                stdout,
                "Unsewed block '{}': removed {} relation(s)",
                args.piece,
                removed.len()
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::SewSeams(args) => {
            let mut created = None;
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                let relation = muslin_core::sew_seams(
                    pattern,
                    &args.piece_a,
                    &args.seam_a,
                    &args.piece_b,
                    &args.seam_b,
                    args.name.as_deref(),
                    args.reverse_b,
                )?;
                writeln!(
                    stdout,
                    "Sewed '{}': {}.{} <-> {}.{}",
                    relation.id,
                    relation.a.piece,
                    relation.a.seam,
                    relation.b.piece,
                    relation.b.seam
                )?;
                created = Some(relation.id);
                Ok(())
            })?;
            let _ = created;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::UnsewSeams(args) => {
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::unsew_seams(pattern, &args.id)
            })?;
            writeln!(stdout, "Unsewed seam relation '{}'", args.id)?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::ListSewing(args) => {
            let pattern = Pattern::load(&args.input)
                .with_context(|| format!("loading pattern {}", args.input.display()))?;
            if args.json {
                writeln!(
                    stdout,
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "count": pattern.sewing.len(),
                        "sewing": pattern.sewing,
                    }))?
                )?;
            } else {
                writeln!(stdout, "{} sewing relation(s)", pattern.sewing.len())?;
                for relation in &pattern.sewing {
                    writeln!(
                        stdout,
                        "  {}: {}.{} <-> {}.{} (stage {}, reverse_b={})",
                        relation.id,
                        relation.a.piece,
                        relation.a.seam,
                        relation.b.piece,
                        relation.b.seam,
                        relation.stage,
                        relation.reverse_b
                    )?;
                }
            }
        }
        Command::Rig(args) => match args.command {
            cli::RigCommand::List(list) => {
                let mut doc = load_rig_doc(&list.input)?;
                ensure_rig_doc(&mut doc)?;
                let rig = rig_doc_ref(&doc);
                if list.json {
                    writeln!(stdout, "{}", serde_json::to_string_pretty(rig)?)?;
                } else {
                    writeln!(
                        stdout,
                        "Rig: {} joints, {} clips, {} IK handle(s)",
                        rig.joints.len(),
                        rig.clips.len(),
                        rig.ik_handles.len()
                    )?;
                    for (index, joint) in rig.joints.iter().enumerate() {
                        writeln!(
                            stdout,
                            "  [{index}] {} parent={:?} at ({:.3}, {:.3}, {:.3})",
                            joint.name,
                            joint.parent,
                            joint.rest_position_m[0],
                            joint.rest_position_m[1],
                            joint.rest_position_m[2]
                        )?;
                    }
                    for handle in &rig.ik_handles {
                        writeln!(
                            stdout,
                            "  IK {} -> joint {} ({}) chain_root {} target ({:.3}, {:.3}, {:.3})",
                            handle.id,
                            handle.joint,
                            rig.joints[handle.joint].name,
                            handle.chain_root,
                            handle.target_position_m[0],
                            handle.target_position_m[1],
                            handle.target_position_m[2]
                        )?;
                    }
                    for clip in &rig.clips {
                        writeln!(
                            stdout,
                            "  clip {}: {} key(s), {} track(s)",
                            clip.name,
                            clip.times_s.len(),
                            clip.tracks.len()
                        )?;
                    }
                }
            }
            cli::RigCommand::AddJoint(args) => {
                let message = edit_rig_doc(&args.input, args.output.as_deref(), |rig| {
                    let index = muslin_core::add_joint(
                        rig,
                        &args.name,
                        args.parent,
                        [args.x, args.y, args.z],
                    )?;
                    Ok(format!("Added joint [{index}] '{}'", args.name))
                })?;
                writeln!(stdout, "{message}")?;
            }
            cli::RigCommand::RemoveJoint(args) => {
                let message = edit_rig_doc(&args.input, args.output.as_deref(), |rig| {
                    let index = rig_joint_index(rig, &args.joint)?;
                    let name = rig.joints[index].name.clone();
                    muslin_core::remove_joint(rig, index)?;
                    Ok(format!("Removed joint [{index}] '{name}'"))
                })?;
                writeln!(stdout, "{message}")?;
            }
            cli::RigCommand::MoveJoint(args) => {
                let message = edit_rig_doc(&args.input, args.output.as_deref(), |rig| {
                    muslin_core::move_joint(rig, &args.joint, [args.x, args.y, args.z])?;
                    Ok(format!(
                        "Moved joint '{}' to ({:.3}, {:.3}, {:.3})",
                        args.joint, args.x, args.y, args.z
                    ))
                })?;
                writeln!(stdout, "{message}")?;
            }
            cli::RigCommand::RenameJoint(args) => {
                let message = edit_rig_doc(&args.input, args.output.as_deref(), |rig| {
                    muslin_core::rename_joint(rig, &args.joint, &args.name)?;
                    Ok(format!("Renamed joint '{}' to '{}'", args.joint, args.name))
                })?;
                writeln!(stdout, "{message}")?;
            }
            cli::RigCommand::SetParent(args) => {
                if args.parent.is_none() && !args.root {
                    bail!("rig set-parent needs --parent or --root");
                }
                let parent = if args.root { None } else { args.parent };
                let message = edit_rig_doc(&args.input, args.output.as_deref(), |rig| {
                    muslin_core::set_joint_parent(rig, &args.joint, parent)?;
                    Ok(format!(
                        "Set parent of joint '{}' to {:?}",
                        args.joint, parent
                    ))
                })?;
                writeln!(stdout, "{message}")?;
            }
            cli::RigCommand::AddIk(args) => {
                let message = edit_rig_doc(&args.input, args.output.as_deref(), |rig| {
                    let handle = muslin_core::add_ik_handle(
                        rig,
                        &args.id,
                        &args.joint,
                        [args.x, args.y, args.z],
                        args.chain_root,
                    )?;
                    Ok(format!(
                        "Added IK handle '{}' on joint {} chain root {}",
                        handle.id, handle.joint, handle.chain_root
                    ))
                })?;
                writeln!(stdout, "{message}")?;
            }
            cli::RigCommand::SolveIk(args) => {
                let message = edit_rig_doc(&args.input, args.output.as_deref(), |rig| {
                    let clip = muslin_core::apply_ik_handle(rig, &args.id, args.clip.as_deref())?;
                    Ok(format!("Solved IK handle '{}' into clip '{clip}'", args.id))
                })?;
                writeln!(stdout, "{message}")?;
            }
            cli::RigCommand::Retarget(args) => {
                let source_doc = load_rig_doc(&args.source)?;
                let source_rig = rig_doc_ref(&source_doc).clone();
                let message = edit_rig_doc(&args.input, args.output.as_deref(), |rig| {
                    let clip = muslin_core::retarget_clip(
                        &source_rig,
                        &args.clip,
                        rig,
                        args.name.as_deref(),
                    )?;
                    Ok(format!(
                        "Retargeted clip '{}' as '{}' ({} tracks)",
                        args.clip,
                        clip.name,
                        clip.tracks.len()
                    ))
                })?;
                writeln!(stdout, "{message}")?;
            }
        },
        Command::ExportRig(args) => {
            let mut result = muslin_core::SimulationResult::load(&args.input)
                .with_context(|| format!("loading result {}", args.input.display()))?;
            if result.rig.is_none() {
                result.rig = Some(muslin_core::generate_rig(&result));
                result.validate()?;
            }
            let rig = result.rig.as_ref().expect("rig was generated");
            if let Some(path) = &args.json {
                std::fs::write(path, serde_json::to_string_pretty(rig)?)
                    .with_context(|| format!("writing rig JSON {}", path.display()))?;
                writeln!(stdout, "Wrote rig JSON: {}", path.display())?;
            }
            let options = muslin_core::GltfOptions::default();
            if let Some(path) = &args.gltf {
                let bytes = muslin_core::write_gltf(&result, path, &options)?;
                writeln!(stdout, "Wrote rig glTF: {} ({bytes} bytes)", path.display())?;
            }
            if let Some(path) = &args.glb {
                let bytes = muslin_core::write_glb(&result, path, &options)?;
                writeln!(stdout, "Wrote rig GLB: {} ({bytes} bytes)", path.display())?;
            }
            let clip_names: Vec<&str> = rig.clips.iter().map(|clip| clip.name.as_str()).collect();
            writeln!(
                stdout,
                "Rig: {} joints, {} skinned vertices, clips: {}",
                rig.joints.len(),
                rig.vertex_joints.len(),
                clip_names.join(", ")
            )?;
        }
        Command::ImportPattern(args) => {
            let options = muslin_core::PatternImportOptions {
                scale: args.scale,
                layer: args.layer,
                sew_matching_edges: !args.no_sew,
            };
            let (pattern, report) = muslin_core::import_pattern_file(&args.input, &options)
                .with_context(|| format!("importing pattern {}", args.input.display()))?;
            let mut pattern = pattern;
            if let Some(name) = &args.name {
                pattern.name = name.clone();
            }
            pattern.validate()?;
            if let Some(output) = &args.output {
                pattern
                    .save(output)
                    .with_context(|| format!("saving pattern {}", output.display()))?;
            }
            if args.json {
                writeln!(stdout, "{}", serde_json::to_string_pretty(&report)?)?;
            } else {
                let ignored = if report.ignored_metadata.is_empty() {
                    "none".to_owned()
                } else {
                    report.ignored_metadata.join(", ")
                };
                writeln!(
                    stdout,
                    "Imported {} pattern '{}': {} pieces, {} holes, {} grain lines, {} notches, {} seam allowance rules, {} annotations, {} seam lines, {} sewing relations ({:.3} ms, {:.3} mm/unit, source units {}); approximations: {}; refusals: {}; ignored metadata: {}",
                    report.format,
                    args.input.display(),
                    report.piece_count,
                    report.hole_count,
                    report.grainline_count,
                    report.notch_count,
                    report.seam_allowance_count,
                    report.annotation_count,
                    report.seam_count,
                    report.sewing_relation_count,
                    report.elapsed_ms,
                    report.mm_per_unit,
                    report.source_units,
                    if report.approximations.is_empty() { "none".to_owned() } else { report.approximations.join(" | ") },
                    if report.refusals.is_empty() { "none".to_owned() } else { report.refusals.join(" | ") },
                    ignored
                )?;
                if let Some(output) = &args.output {
                    writeln!(stdout, "Saved {}", output.display())?;
                }
            }
        }
        Command::Grade(args) => match args.command {
            cli::GradeCommand::Table(table) => {
                let rows = muslin_core::measurement_table();
                if table.json {
                    writeln!(stdout, "{}", serde_json::to_string_pretty(&rows)?)?;
                } else {
                    writeln!(
                        stdout,
                        "{:<5} {:>7} {:>7} {:>7} {:>9} {:>12}",
                        "Size", "Bust", "Waist", "Hip", "Shoulder", "Back length"
                    )?;
                    writeln!(
                        stdout,
                        "{:<5} {:>5}cm {:>5}cm {:>5}cm {:>7}cm {:>10}cm",
                        "", "", "", "", "", ""
                    )?;
                    for row in rows {
                        writeln!(
                            stdout,
                            "{:<5} {:>8.1} {:>8.1} {:>8.1} {:>10.1} {:>13.1}",
                            row.label,
                            row.bust_cm,
                            row.waist_cm,
                            row.hip_cm,
                            row.shoulder_cm,
                            row.back_length_cm
                        )?;
                    }
                }
            }
            cli::GradeCommand::Rules(rules) => {
                let base: muslin_core::GradeSize = rules.base.into();
                let list = muslin_core::grading_rules(base);
                if rules.json {
                    writeln!(stdout, "{}", serde_json::to_string_pretty(&list)?)?;
                } else {
                    writeln!(stdout, "Grading rules from base size {}", base.label())?;
                    writeln!(
                        stdout,
                        "{:<5} {:>9} {:>9} {:>9} {:>10} {:>12} {:>8} {:>8}",
                        "Size", "dBust", "dWaist", "dHip", "dShoulder", "dBack", "scaleX", "scaleY"
                    )?;
                    for rule in list {
                        writeln!(
                            stdout,
                            "{:<5} {:>+8.1} {:>+8.1} {:>+8.1} {:>+9.1} {:>+11.1} {:>8.4} {:>8.4}",
                            rule.to.label(),
                            rule.bust_delta_cm,
                            rule.waist_delta_cm,
                            rule.hip_delta_cm,
                            rule.shoulder_delta_cm,
                            rule.back_length_delta_cm,
                            rule.scale_x,
                            rule.scale_y
                        )?;
                    }
                }
            }
            cli::GradeCommand::Apply(apply) => {
                let pattern = Pattern::load(&apply.input)
                    .with_context(|| format!("loading pattern {}", apply.input.display()))?;
                let base: muslin_core::GradeSize = apply.base.into();
                let target: muslin_core::GradeSize = apply.size.into();
                let graded = muslin_core::grade_pattern(&pattern, base, target)?;
                let output = apply.output.clone().unwrap_or_else(|| {
                    let stem = apply
                        .input
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .unwrap_or("pattern");
                    apply
                        .input
                        .with_file_name(format!("{stem}-{}.muslin", target.as_str()))
                });
                graded
                    .save(&output)
                    .with_context(|| format!("writing graded pattern {}", output.display()))?;
                let rule = muslin_core::grading_rule(base, target)?;
                let summary = graded.summary()?;
                if apply.json {
                    writeln!(
                        stdout,
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "input": apply.input.display().to_string(),
                            "output": output.display().to_string(),
                            "base": base.as_str(),
                            "size": target.as_str(),
                            "rule": rule,
                            "summary": summary,
                        }))?
                    )?;
                } else {
                    writeln!(
                        stdout,
                        "Graded '{}' from {} to {}: {:.1}% width, {:.1}% length",
                        pattern.name,
                        base.label(),
                        target.label(),
                        rule.scale_x * 100.0,
                        rule.scale_y * 100.0
                    )?;
                    for line in ops::pattern_lines(&summary) {
                        writeln!(stdout, "{line}")?;
                    }
                    writeln!(stdout, "Saved {}", output.display())?;
                }
            }
            cli::GradeCommand::Nest(nest) => {
                let pattern = Pattern::load(&nest.input)
                    .with_context(|| format!("loading pattern {}", nest.input.display()))?;
                let base: muslin_core::GradeSize = nest.base.into();
                let sizes: Vec<muslin_core::GradeSize> = match &nest.sizes {
                    Some(text) => text
                        .split(',')
                        .map(str::trim)
                        .filter(|part| !part.is_empty())
                        .map(|part| part.parse::<muslin_core::GradeSize>())
                        .collect::<muslin_core::Result<Vec<_>>>()?,
                    None => muslin_core::GradeSize::ALL.to_vec(),
                };
                if sizes.is_empty() {
                    bail!("grade nest needs at least one size");
                }
                let nested = muslin_core::grade_nest(&pattern, base, &sizes, nest.spacing)?;
                let output = nest.output.clone().unwrap_or_else(|| {
                    let stem = nest
                        .input
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .unwrap_or("pattern");
                    nest.input.with_file_name(format!("{stem}-nest.muslin"))
                });
                nested
                    .save(&output)
                    .with_context(|| format!("writing graded nest {}", output.display()))?;
                let summary = nested.summary()?;
                if nest.json {
                    writeln!(
                        stdout,
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "input": nest.input.display().to_string(),
                            "output": output.display().to_string(),
                            "base": base.as_str(),
                            "sizes": sizes.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
                            "spacing_mm": nest.spacing,
                            "summary": summary,
                        }))?
                    )?;
                } else {
                    writeln!(
                        stdout,
                        "Built graded nest '{}' from {} for {} sizes: {} pieces",
                        pattern.name,
                        base.label(),
                        sizes.len(),
                        summary.piece_count
                    )?;
                    writeln!(stdout, "Saved {}", output.display())?;
                }
            }
        },
        Command::ExportPattern(args) => {
            let pattern = Pattern::load(&args.input)
                .with_context(|| format!("loading pattern {}", args.input.display()))?;
            let bytes = muslin_core::write_pattern_file(&args.output, &pattern)?;
            let format = args
                .output
                .extension()
                .and_then(|ext| ext.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            let dart_count: usize = pattern
                .pieces
                .iter()
                .flat_map(|piece| piece.internal_lines.iter())
                .filter(|line| line.dart.is_some())
                .count();
            writeln!(
                stdout,
                "Exported pattern {} as {}: {} piece(s), {} pleat(s), {} dart(s), {} notch(es), {} seam allowance rule(s), {} bytes",
                args.input.display(),
                format.to_ascii_uppercase(),
                pattern.pieces.len(),
                pattern.pleats.len(),
                dart_count,
                pattern.notches.len(),
                pattern.seam_allowances.len(),
                bytes
            )?;
        }
        Command::UvEdit(args) => {
            run_uv_edit(&args, &mut stdout)?;
        }
        Command::AddNotch(args) => {
            let mut advanced = None;
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                let notch = muslin_core::add_notch(
                    pattern,
                    &args.piece,
                    &args.segment,
                    args.t,
                    args.kind.into(),
                    args.depth,
                    args.label.clone(),
                    args.id.clone(),
                )?;
                advanced = Some(notch);
                Ok(())
            })?;
            let notch = advanced.expect("add_notch sets the notch");
            let destination = args.output.as_deref().unwrap_or(&args.input);
            writeln!(
                stdout,
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "added": notch,
                    "pattern": destination.display().to_string(),
                    "piece_count": summary.piece_count,
                }))?
            )?;
        }
        Command::SetNotch(args) => {
            let mut advanced = None;
            let _ = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                let notch = muslin_core::set_notch(
                    pattern,
                    &args.id,
                    args.segment.as_deref(),
                    args.t,
                    args.kind.map(Into::into),
                    args.depth,
                    args.label.clone().map(Some),
                )?;
                advanced = Some(notch);
                Ok(())
            })?;
            let notch = advanced.expect("set_notch sets the notch");
            let destination = args.output.as_deref().unwrap_or(&args.input);
            writeln!(
                stdout,
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "updated": notch,
                    "pattern": destination.display().to_string(),
                }))?
            )?;
        }
        Command::RemoveNotch(args) => {
            let mut removed = None;
            let _ = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                removed = Some(muslin_core::remove_notch(pattern, &args.id)?);
                Ok(())
            })?;
            let removed = removed.expect("remove_notch sets the removed notch");
            let destination = args.output.as_deref().unwrap_or(&args.input);
            writeln!(
                stdout,
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "removed": removed,
                    "pattern": destination.display().to_string(),
                }))?
            )?;
        }
        Command::ListNotches(args) => {
            let pattern = Pattern::load(&args.input)
                .with_context(|| format!("loading pattern {}", args.input.display()))?;
            if args.json {
                let summary = muslin_core::markings_summary(&pattern);
                writeln!(stdout, "{}", serde_json::to_string_pretty(&summary)?)?;
            } else if pattern.notches.is_empty() {
                writeln!(stdout, "No notches on {}", args.input.display())?;
            } else {
                for notch in &pattern.notches {
                    writeln!(
                        stdout,
                        "{}: piece={} segment={} t={:.3} kind={} depth={:.1}mm{}",
                        notch.id,
                        notch.piece,
                        notch.segment,
                        notch.t,
                        notch.kind.as_str(),
                        notch.depth_mm,
                        notch
                            .label
                            .as_deref()
                            .map(|label| format!(" label={label}"))
                            .unwrap_or_default()
                    )?;
                }
            }
        }
        Command::SetSeamAllowance(args) => {
            let mut advanced = None;
            let _ = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                match &args.segment {
                    Some(segment) => muslin_core::set_edge_seam_allowance(
                        pattern,
                        &args.piece,
                        segment,
                        args.mm,
                    )?,
                    None => muslin_core::set_piece_seam_allowance(pattern, &args.piece, args.mm)?,
                }
                advanced = Some(muslin_core::markings_summary(pattern));
                Ok(())
            })?;
            let summary = advanced.expect("markings summary set");
            let destination = args.output.as_deref().unwrap_or(&args.input);
            writeln!(
                stdout,
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "piece": args.piece,
                    "segment": args.segment,
                    "allow_mm": args.mm,
                    "pattern": destination.display().to_string(),
                    "seam_allowances": summary.seam_allowances,
                }))?
            )?;
        }
        Command::ListSeamAllowances(args) => {
            let pattern = Pattern::load(&args.input)
                .with_context(|| format!("loading pattern {}", args.input.display()))?;
            if args.json {
                let summary = muslin_core::markings_summary(&pattern);
                writeln!(stdout, "{}", serde_json::to_string_pretty(&summary)?)?;
            } else if pattern.seam_allowances.is_empty() {
                writeln!(
                    stdout,
                    "No seam allowance rules on {}",
                    args.input.display()
                )?;
            } else {
                for rule in &pattern.seam_allowances {
                    writeln!(
                        stdout,
                        "piece={} segment={} allowance={:.1}mm",
                        rule.piece,
                        rule.segment.as_deref().unwrap_or("(piece default)"),
                        rule.allow_mm
                    )?;
                }
            }
        }
        Command::Retopologize(args) => {
            run_retopologize(&args, &mut stdout)?;
        }
        Command::ImportMotion(args) => {
            let clip = muslin_core::import_motion_file(&args.input, args.name.as_deref())
                .with_context(|| format!("importing motion {}", args.input.display()))?;
            let retime = motion_retime(&args.retime);
            let retimed = muslin_core::retime_motion_clip(&clip, &retime)?;
            let mut rig_info: Option<serde_json::Value> = None;
            if let Some(result_path) = &args.rig_result {
                let mut result = muslin_core::SimulationResult::load(result_path)
                    .with_context(|| format!("loading result {}", result_path.display()))?;
                if result.rig.is_none() {
                    result.rig = Some(muslin_core::generate_rig(&result));
                }
                let rig = result.rig.as_mut().expect("rig ensured");
                let mapped = muslin_core::retarget_motion_to_rig(
                    rig,
                    &clip,
                    &retime,
                    args.clip_name.as_deref(),
                )?;
                result.validate()?;
                let destination = args.rig_output.as_deref().unwrap_or(result_path);
                result
                    .save(destination)
                    .with_context(|| format!("writing result {}", destination.display()))?;
                rig_info = Some(serde_json::json!({
                    "result": destination.display().to_string(),
                    "clip": mapped.name,
                    "tracks": mapped.tracks.len(),
                    "keys": mapped.times_s.len(),
                }));
            }
            if let Some(output) = &args.output {
                muslin_core::write_motion_clip(&retimed, output)?;
            }
            if args.json {
                writeln!(
                    stdout,
                    "{}",
                    serde_json::to_string_pretty(&motion_json(
                        &clip,
                        &retimed,
                        rig_info,
                        args.output.as_deref(),
                    ))?
                )?;
            } else {
                write_motion_lines(&mut stdout, "Imported", &clip, &retimed)?;
                if let Some(info) = &rig_info {
                    writeln!(
                        stdout,
                        "Applied clip '{}' to rig in {}: {} tracks, {} keys",
                        info["clip"].as_str().unwrap_or(""),
                        info["result"].as_str().unwrap_or(""),
                        info["tracks"].as_u64().unwrap_or(0),
                        info["keys"].as_u64().unwrap_or(0)
                    )?;
                }
                if let Some(output) = &args.output {
                    writeln!(stdout, "Saved motion clip: {}", output.display())?;
                }
            }
        }
        Command::RetimeMotion(args) => {
            let clip = load_motion_any(&args.input)?;
            let retime = motion_retime(&args.retime);
            let retimed = muslin_core::retime_motion_clip(&clip, &retime)?;
            muslin_core::write_motion_clip(&retimed, &args.output)?;
            if args.json {
                writeln!(
                    stdout,
                    "{}",
                    serde_json::to_string_pretty(&motion_json(
                        &clip,
                        &retimed,
                        None,
                        Some(&args.output)
                    ))?
                )?;
            } else {
                write_motion_lines(&mut stdout, "Retimed", &clip, &retimed)?;
                writeln!(stdout, "Saved motion clip: {}", args.output.display())?;
            }
        }
        Command::BlendMotion(args) => {
            let a = load_motion_any(&args.a)?;
            let b = load_motion_any(&args.b)?;
            let name = args
                .name
                .clone()
                .unwrap_or_else(|| format!("{}+{}", a.name, b.name));
            let blended = muslin_core::blend_motion_clips(&a, &b, args.weight, &name)?;
            muslin_core::write_motion_clip(&blended, &args.output)?;
            if args.json {
                writeln!(
                    stdout,
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "a": a.name,
                        "b": b.name,
                        "weight": args.weight,
                        "clip": motion_json(&a, &blended, None, Some(&args.output)),
                    }))?
                )?;
            } else {
                writeln!(
                    stdout,
                    "Blended '{}' + '{}' at weight {:.2} -> '{}': {} joints, {:.3} s, {} keys",
                    a.name,
                    b.name,
                    args.weight,
                    blended.name,
                    blended.tracks.len(),
                    blended.duration_s,
                    blended.times_s.len()
                )?;
                writeln!(stdout, "Saved motion clip: {}", args.output.display())?;
            }
        }
        Command::RetargetMotion(args) => {
            let clip = load_motion_any(&args.input)?;
            let retime = motion_retime(&args.retime);
            let mut result = muslin_core::SimulationResult::load(&args.rig_result)
                .with_context(|| format!("loading result {}", args.rig_result.display()))?;
            if result.rig.is_none() {
                result.rig = Some(muslin_core::generate_rig(&result));
            }
            let rig = result.rig.as_mut().expect("rig ensured");
            let mapped = muslin_core::retarget_motion_to_rig(
                rig,
                &clip,
                &retime,
                args.clip_name.as_deref(),
            )?;
            result.validate()?;
            let destination = args.rig_output.as_deref().unwrap_or(&args.rig_result);
            result
                .save(destination)
                .with_context(|| format!("writing result {}", destination.display()))?;
            if args.json {
                writeln!(
                    stdout,
                    "{}",
                    serde_json::to_string_pretty(&motion_json(
                        &clip,
                        &muslin_core::retime_motion_clip(&clip, &retime)?,
                        Some(serde_json::json!({
                            "result": destination.display().to_string(),
                            "clip": mapped.name,
                            "tracks": mapped.tracks.len(),
                            "keys": mapped.times_s.len(),
                        })),
                        None
                    ))?
                )?;
            } else {
                writeln!(
                    stdout,
                    "Retargeted motion '{}' onto rig in {} as '{}': {} tracks, {} keys",
                    clip.name,
                    destination.display(),
                    mapped.name,
                    mapped.tracks.len(),
                    mapped.times_s.len()
                )?;
            }
        }
        Command::Bench(args) => {
            let report = muslin_core::run_benchmarks(args.runs)
                .map_err(anyhow::Error::msg)
                .context("running benchmarks")?;
            if let Some(path) = &args.json {
                report.write_json(path)?;
            }
            if let Some(path) = &args.markdown {
                if let Some(parent) = path.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent)?;
                    }
                }
                std::fs::write(path, report.to_markdown())
                    .with_context(|| format!("writing markdown {}", path.display()))?;
            }
            if args.json_stdout {
                writeln!(stdout, "{}", report.to_json()?)?;
            } else {
                write!(stdout, "{}", report.to_markdown())?;
            }
        }
        Command::Blocks(args) => match args.command {
            cli::BlocksCommand::List(list) => {
                let blocks =
                    muslin_core::list_blocks(list.kind.map(Into::into), list.size.map(Into::into));
                if list.json {
                    writeln!(stdout, "{}", serde_json::to_string_pretty(&blocks)?)?;
                } else {
                    writeln!(stdout, "{} block(s)", blocks.len())?;
                    for block in blocks {
                        writeln!(
                            stdout,
                            "  {:<7} {:<3} {:<34} {} pieces  {:.0} x {:.0} mm",
                            block.kind,
                            block.size.label(),
                            block.name,
                            block.piece_count,
                            block.width_mm,
                            block.height_mm
                        )?;
                    }
                }
            }
            cli::BlocksCommand::Show(show) => {
                let block = muslin_core::get_block(show.kind.into(), show.size.into());
                if show.json {
                    writeln!(stdout, "{}", serde_json::to_string_pretty(&block)?)?;
                } else {
                    let m = block.measurements;
                    writeln!(stdout, "{}", block.name)?;
                    writeln!(stdout, "  kind:         {}", block.kind)?;
                    writeln!(stdout, "  size:         {}", block.size.label())?;
                    writeln!(stdout, "  description:  {}", block.description)?;
                    writeln!(stdout, "  pieces:       {}", block.pieces.join(", "))?;
                    writeln!(
                        stdout,
                        "  bounds:       {:.0} x {:.0} mm",
                        block.width_mm, block.height_mm
                    )?;
                    writeln!(
                        stdout,
                        "  measurements: chest {:.0} cm, waist {:.0} cm, hip {:.0} cm",
                        m.chest_cm, m.waist_cm, m.hip_cm
                    )?;
                    writeln!(
                        stdout,
                        "  lengths:      bodice {:.0} mm, sleeve {:.0} mm, skirt {:.0} mm",
                        m.bodice_length_mm, m.sleeve_length_mm, m.skirt_length_mm
                    )?;
                }
            }
        },
        Command::AddBlock(args) => {
            let mut inserted = Vec::new();
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                inserted = muslin_core::insert_block(
                    pattern,
                    args.kind.into(),
                    args.size.into(),
                    args.x,
                    args.y,
                    args.prefix.as_deref(),
                )?;
                Ok(())
            })?;
            writeln!(
                stdout,
                "Inserted {} block ({}): {}",
                muslin_core::BlockKind::from(args.kind),
                muslin_core::BlockSize::from(args.size).label(),
                inserted.join(", ")
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::Regression(args) => {
            let report = muslin_core::run_regression_dir(&args.dir, args.runs)
                .with_context(|| format!("running regression scenes in {}", args.dir.display()))?;
            if let Some(path) = &args.out {
                std::fs::write(path, report.to_json()?)
                    .with_context(|| format!("writing regression report {}", path.display()))?;
            }
            if args.json {
                writeln!(stdout, "{}", report.to_json()?)?;
            } else {
                writeln!(
                    stdout,
                    "Regression: {} scenes, {} run(s) each, {:.1} ms total",
                    report.scenes.len(),
                    report.runs_per_scene,
                    report.total_elapsed_ms
                )?;
                for scene in &report.scenes {
                    let mean_ms = if scene.run_ms.is_empty() {
                        0.0
                    } else {
                        scene.run_ms.iter().sum::<f64>() / scene.run_ms.len() as f64
                    };
                    writeln!(
                        stdout,
                        "  {}: deterministic={} stable={} hash={} mean={:.1} ms particles={} max_speed={:.4} m/s",
                        scene.name,
                        scene.deterministic,
                        scene.stable,
                        scene.hash,
                        mean_ms,
                        scene.particle_count,
                        scene.max_speed_m_s
                    )?;
                    if let Some(err) = &scene.error {
                        writeln!(stdout, "    error: {err}")?;
                    }
                }
                writeln!(
                    stdout,
                    "All deterministic: {} | All stable: {}",
                    report.all_deterministic, report.all_stable
                )?;
            }
            if !report.all_deterministic || !report.all_stable {
                bail!("regression scenes were not all deterministic and stable");
            }
        }
        Command::Batch(args) => {
            batch::run_script(&args.script, &mut stdout)?;
        }
        Command::Fabric(args) => match args.command {
            cli::FabricCommand::List(list) => {
                let query = list.search.as_deref().unwrap_or("");
                let presets = muslin_core::search_fabrics(query);
                if list.json {
                    writeln!(stdout, "{}", serde_json::to_string_pretty(&presets)?)?;
                } else {
                    writeln!(
                        stdout,
                        "{} fabric preset(s){}",
                        presets.len(),
                        if query.is_empty() {
                            String::new()
                        } else {
                            format!(" matching '{query}'")
                        }
                    )?;
                    for info in presets {
                        let params = info.kind.params();
                        writeln!(
                            stdout,
                            "{:<16} {:<10} {:<42} {:>5.0} g/m2  {:.2} mm",
                            info.id,
                            info.category,
                            info.name,
                            params.density_g_m2,
                            params.thickness_mm
                        )?;
                    }
                }
            }
            cli::FabricCommand::Show(show) => {
                let presets = muslin_core::search_fabrics(&show.name);
                let info = presets
                    .iter()
                    .find(|info| {
                        info.id.eq_ignore_ascii_case(&show.name)
                            || info.name.eq_ignore_ascii_case(&show.name)
                    })
                    .or_else(|| presets.first())
                    .ok_or_else(|| anyhow::anyhow!("unknown fabric preset '{}'", show.name))?;
                if show.json {
                    writeln!(stdout, "{}", serde_json::to_string_pretty(info)?)?;
                } else {
                    let params = info.kind.params();
                    writeln!(stdout, "Fabric preset: {}", info.name)?;
                    writeln!(stdout, "  id:          {}", info.id)?;
                    writeln!(stdout, "  category:    {}", info.category)?;
                    writeln!(stdout, "  description: {}", info.description)?;
                    writeln!(stdout, "  tags:        {}", info.tags.join(", "))?;
                    writeln!(stdout, "  density:     {:.0} g/m2", params.density_g_m2)?;
                    writeln!(stdout, "  thickness:   {:.2} mm", params.thickness_mm)?;
                    writeln!(stdout, "  stretch:     {:.2}", params.stretch_stiffness)?;
                    writeln!(stdout, "  bend:        {:.2}", params.bend_stiffness)?;
                    writeln!(stdout, "  shear:       {:.2}", params.shear_stiffness)?;
                    writeln!(stdout, "  friction:    {:.2}", params.friction)?;
                }
            }
        },
        Command::Mcp(args) => {
            let mut server = McpServer::new();
            if let Some(path) = &args.load {
                server
                    .open_pattern_file(path)
                    .with_context(|| format!("loading pattern {}", path.display()))?;
            }
            // stdout is reserved for JSON-RPC frames from here on.
            drop(stdout);
            server
                .serve_stdio()
                .context("MCP server stopped with an I/O error")?;
        }
    }
    Ok(())
}

enum RigDoc {
    Result(Box<muslin_core::SimulationResult>),
    Rig(muslin_core::RigData),
}

fn load_rig_doc(path: &std::path::Path) -> Result<RigDoc> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("reading rig file {}", path.display()))?;
    if let Ok(result) = serde_json::from_str::<muslin_core::SimulationResult>(&text) {
        return Ok(RigDoc::Result(Box::new(result)));
    }
    let rig = serde_json::from_str::<muslin_core::RigData>(&text)
        .with_context(|| format!("parsing rig file {}", path.display()))?;
    Ok(RigDoc::Rig(rig))
}

fn ensure_rig_doc(doc: &mut RigDoc) -> Result<()> {
    if let RigDoc::Result(result) = doc {
        if result.rig.is_none() {
            if result.frames.len() < 2 {
                bail!("result has no rig and fewer than two captured frames; simulate with --rig-animation first");
            }
            let rig = muslin_core::generate_rig(result);
            result.rig = Some(rig);
        }
    }
    Ok(())
}

fn rig_doc_ref(doc: &RigDoc) -> &muslin_core::RigData {
    match doc {
        RigDoc::Result(result) => result.rig.as_ref().expect("rig ensured"),
        RigDoc::Rig(rig) => rig,
    }
}

fn motion_retime(args: &cli::MotionRetimeArgs) -> muslin_core::MotionRetime {
    let defaults = muslin_core::MotionRetime::default();
    muslin_core::MotionRetime {
        speed: args.speed.unwrap_or(defaults.speed),
        start_s: args.start.unwrap_or(defaults.start_s),
        duration_s: args.duration.or(defaults.duration_s),
        sample_fps: args.fps.unwrap_or(defaults.sample_fps),
    }
}

fn load_motion_any(path: &std::path::Path) -> Result<muslin_core::MotionClip> {
    let is_json = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("json"))
        .unwrap_or(false);
    let clip = if is_json {
        muslin_core::load_motion_clip(path)
    } else {
        muslin_core::import_motion_file(path, None)
    };
    clip.with_context(|| format!("loading motion clip {}", path.display()))
}

fn motion_json(
    clip: &muslin_core::MotionClip,
    retimed: &muslin_core::MotionClip,
    rig: Option<serde_json::Value>,
    output: Option<&std::path::Path>,
) -> serde_json::Value {
    serde_json::json!({
        "name": clip.name,
        "source_format": clip.source_format,
        "source_joint_count": clip.source_joint_count,
        "source_frame_count": clip.source_frame_count,
        "fps": clip.fps,
        "duration_s": clip.duration_s,
        "joint_names": clip.joint_names,
        "track_count": clip.tracks.len(),
        "retimed": {
            "name": retimed.name,
            "fps": retimed.fps,
            "duration_s": retimed.duration_s,
            "key_count": retimed.times_s.len(),
            "track_count": retimed.tracks.len(),
        },
        "rig": rig,
        "output": output.map(|path| path.display().to_string()),
    })
}

fn write_motion_lines(
    stdout: &mut impl Write,
    verb: &str,
    clip: &muslin_core::MotionClip,
    retimed: &muslin_core::MotionClip,
) -> Result<()> {
    writeln!(
        stdout,
        "{verb} {} motion '{}': {} joints, {} frames, {:.2} fps, {:.3} s; retimed {:.3} s at {:.2} fps ({} keys)",
        clip.source_format.to_ascii_uppercase(),
        clip.name,
        clip.tracks.len(),
        clip.source_frame_count,
        clip.fps,
        clip.duration_s,
        retimed.duration_s,
        retimed.fps,
        retimed.times_s.len()
    )?;
    Ok(())
}

fn rig_joint_index(rig: &muslin_core::RigData, joint: &str) -> Result<usize> {
    if let Ok(index) = joint.parse::<usize>() {
        if index < rig.joints.len() {
            return Ok(index);
        }
    }
    rig.joints
        .iter()
        .position(|candidate| candidate.name == joint)
        .ok_or_else(|| anyhow::anyhow!("rig joint '{joint}' not found"))
}

fn quick_sim_config(
    steps: usize,
    spacing: f64,
    substeps: usize,
    iterations: usize,
    no_avatar: bool,
) -> muslin_core::SimConfig {
    muslin_core::SimConfig {
        avatar: !no_avatar,
        steps,
        spacing_mm: spacing,
        substeps,
        iterations,
        ..muslin_core::SimConfig::default()
    }
}

fn require_uv_edge(args: &cli::UvEditArgs) -> Result<(u32, u32)> {
    let a = args
        .a
        .ok_or_else(|| anyhow::anyhow!("--a is required for {}", args.action.as_str()))?;
    let b = args
        .b
        .ok_or_else(|| anyhow::anyhow!("--b is required for {}", args.action.as_str()))?;
    Ok((a, b))
}

fn run_uv_edit(args: &cli::UvEditArgs, stdout: &mut impl Write) -> Result<()> {
    use cli::UvEditActionArg as Action;
    let mut pattern = Pattern::load(&args.input)
        .with_context(|| format!("loading pattern {}", args.input.display()))?;
    let config = quick_sim_config(
        args.steps,
        args.spacing,
        args.substeps,
        args.iterations,
        args.no_avatar,
    );
    config.validate().map_err(anyhow::Error::msg)?;
    let result = muslin_core::simulate(&pattern, &config)?;
    let created_document = pattern.uv_edit.is_none();
    let mut document = pattern
        .uv_edit
        .clone()
        .unwrap_or_else(|| muslin_core::UvEditDocument::new(&pattern.name, &result));
    document.validate_against(&result).map_err(|err| {
        anyhow::anyhow!(
            "{err}; use the simulation flags that match the mesh the UV edit was created with (--steps/--spacing/--substeps/--iterations/--no-avatar)"
        )
    })?;
    let (layout, _) = document.apply(&result)?;
    let island_count = layout.islands.len();
    let changed = match args.action {
        Action::MarkSeam => {
            let (a, b) = require_uv_edge(args)?;
            document.mark_seam(&result, a, b)?
        }
        Action::UnmarkSeam => {
            let (a, b) = require_uv_edge(args)?;
            document.unmark_seam(&result, a, b)?
        }
        Action::Islands | Action::Overlap => false,
        Action::MoveIsland => {
            let island = args
                .island
                .ok_or_else(|| anyhow::anyhow!("--island is required for move-island"))?;
            document.move_island(island, args.dx, args.dy, island_count)?
        }
        Action::RotateIsland => {
            let island = args
                .island
                .ok_or_else(|| anyhow::anyhow!("--island is required for rotate-island"))?;
            let degrees = args
                .degrees
                .ok_or_else(|| anyhow::anyhow!("--degrees is required for rotate-island"))?;
            document.rotate_island(island, degrees, island_count)?
        }
        Action::ScaleIsland => {
            let island = args
                .island
                .ok_or_else(|| anyhow::anyhow!("--island is required for scale-island"))?;
            let factor = args
                .factor
                .ok_or_else(|| anyhow::anyhow!("--factor is required for scale-island"))?;
            document.scale_island(island, factor, island_count)?
        }
        Action::Repack => document.repack(),
        Action::Undo => document.undo(),
        Action::Redo => document.redo(),
    };
    let (layout, overlap) = document.apply(&result)?;
    if let Some(path) = &args.state_out {
        document.save(path)?;
    }
    pattern.uv_edit = Some(document.clone());
    if !args.no_save {
        pattern
            .save(&args.input)
            .with_context(|| format!("writing pattern {}", args.input.display()))?;
    }
    let seams = document.seam_set();
    let slots = muslin_core::uv::uv_island_uv_slots(&result, &layout, &seams);
    let islands: Vec<serde_json::Value> = layout
        .islands
        .iter()
        .enumerate()
        .map(|(index, info)| {
            let transform = document.island_transform(index);
            serde_json::json!({
                "index": index,
                "piece": info.piece,
                "triangle_count": info.triangle_count,
                "vertex_count": info.vertex_count,
                "flatten": info.flatten,
                "rotated": info.rotated,
                "atlas_width": info.atlas_width,
                "atlas_height": info.atlas_height,
                "uv_count": slots.get(index).map(Vec::len).unwrap_or(0),
                "transform": {
                    "offset": transform.offset,
                    "rotation_deg": transform.rotation_deg,
                    "scale": transform.scale,
                },
            })
        })
        .collect();
    let badge = if overlap.overlap_free {
        "overlap-free".to_owned()
    } else {
        format!("{} overlapping pair(s)", overlap.overlapping_pairs)
    };
    let value = serde_json::json!({
        "action": args.action.as_str(),
        "changed": changed,
        "pattern": args.input.display().to_string(),
        "saved": !args.no_save,
        "created_document": created_document,
        "manual_seams": document.manual_seams,
        "seam_count": document.manual_seams.len(),
        "island_count": layout.islands.len(),
        "overlap_free": overlap.overlap_free,
        "overlapping_pairs": overlap.overlapping_pairs,
        "overlapping_islands": overlap.overlapping_islands,
        "checked_islands": overlap.checked_islands,
        "overlap_badge": badge,
        "islands": islands,
        "undo_depth": document.undo.len(),
        "redo_depth": document.redo.len(),
        "atlas_coverage": layout.atlas_coverage,
        "stats": layout.stats,
        "mesh": {
            "vertices": result.positions_m.len(),
            "triangles": result.triangles.len(),
        },
    });
    writeln!(stdout, "{}", serde_json::to_string_pretty(&value)?)?;
    Ok(())
}

fn retopo_mesh_obj_string(
    result: &muslin_core::SimulationResult,
    mesh: &muslin_core::RetopoMesh,
) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Muslin {} field-aligned quad retopo",
        result.muslin_version
    );
    let _ = writeln!(out, "# pattern: {}", result.pattern_name);
    let _ = writeln!(out, "# mode: {}", mesh.mode);
    let _ = writeln!(out, "# vertices: {}", mesh.positions_m.len());
    let _ = writeln!(out, "# quads: {}", mesh.quads.len());
    let _ = writeln!(out, "# leftover triangles: {}", mesh.triangles.len());
    let _ = writeln!(
        out,
        "# edge loops: {}, boundary edges: {}",
        mesh.loop_count, mesh.boundary_edges
    );
    let _ = writeln!(
        out,
        "# surface distance mean (mm): {:.4}, max (mm): {:.4}",
        mesh.surface_distance_mean_mm, mesh.surface_distance_max_mm
    );
    let _ = writeln!(out, "o muslin_cloth_retopo");
    for point in &mesh.positions_m {
        let _ = writeln!(out, "v {:.6} {:.6} {:.6}", point.x, point.y, point.z);
    }
    for uv in &mesh.uvs {
        let _ = writeln!(out, "vt {:.6} {:.6}", uv[0], uv[1]);
    }
    for normal in &mesh.normals {
        let _ = writeln!(out, "vn {:.6} {:.6} {:.6}", normal.x, normal.y, normal.z);
    }
    for (piece_index, piece) in result.pieces.iter().enumerate() {
        let _ = writeln!(out, "g {}", piece.id.replace(char::is_whitespace, "_"));
        for (quad, &owner) in mesh.quads.iter().zip(&mesh.quad_pieces) {
            if owner != piece_index {
                continue;
            }
            let a = quad[0] as usize + 1;
            let b = quad[1] as usize + 1;
            let c = quad[2] as usize + 1;
            let d = quad[3] as usize + 1;
            let _ = writeln!(out, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c} {d}/{d}/{d}");
        }
    }
    out
}

fn run_retopologize(args: &cli::RetopologizeArgs, stdout: &mut impl Write) -> Result<()> {
    let pattern = Pattern::load(&args.input)
        .with_context(|| format!("loading pattern {}", args.input.display()))?;
    let config = quick_sim_config(
        args.steps,
        args.spacing,
        args.substeps,
        args.iterations,
        args.no_avatar,
    );
    config.validate().map_err(anyhow::Error::msg)?;
    let result = muslin_core::simulate(&pattern, &config)?;
    let uv_method: muslin_core::UvMethod = args.uv_mode.into();
    let mesh = match args.mode {
        cli::RetopoModeArg::TargetEdge => {
            muslin_core::retopologize_with_edge_length(&result, args.target_edge_mm, uv_method)?
        }
        cli::RetopoModeArg::FieldAligned => muslin_core::field_aligned_retopology(
            &result,
            &muslin_core::FieldRetopoOptions {
                uv_method,
                target_edge_mm: args.target_edge_mm,
                target_quads: None,
                relax_iterations: 2,
            },
        )?,
    };
    let overlap = muslin_core::uv_overlap_report(&result, &mesh.uv_layout)?;
    if let Some(out) = &args.out {
        if let Some(parent) = out.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let text = retopo_mesh_obj_string(&result, &mesh);
        std::fs::write(out, text.as_bytes())
            .with_context(|| format!("writing retopologised OBJ {}", out.display()))?;
    }
    let value = serde_json::json!({
        "mode": mesh.mode.to_string(),
        "pattern": args.input.display().to_string(),
        "target_edge_mm": args.target_edge_mm,
        "mean_edge_mm": mesh.mean_edge_mm,
        "quad_ratio": mesh.quad_coverage(),
        "quads": mesh.quads.len(),
        "triangles": mesh.triangles.len(),
        "vertices": mesh.positions_m.len(),
        "quad_only": mesh.quad_only,
        "loop_count": mesh.loop_count,
        "boundary_edges": mesh.boundary_edges,
        "surface_distance_mean_mm": mesh.surface_distance_mean_mm,
        "surface_distance_max_mm": mesh.surface_distance_max_mm,
        "field_alignment_deg": mesh.field_alignment_deg,
        "uv_island_count": mesh.uv_layout.island_count,
        "uv_method": mesh.uv_method.to_string(),
        "overlap_free": overlap.overlap_free,
        "overlapping_pairs": overlap.overlapping_pairs,
        "source_triangles": mesh.source_triangle_count,
        "out": args.out.as_ref().map(|path| path.display().to_string()),
    });
    if args.json {
        writeln!(stdout, "{}", serde_json::to_string_pretty(&value)?)?;
    } else {
        writeln!(
            stdout,
            "Retopologised {} with mode {}: {} quad(s), quad ratio {:.3}, {} edge loop(s), {} boundary edge(s), mean edge {:.2} mm, surface distance mean {:.3} mm / max {:.3} mm, field alignment {:.1} deg, {} UV island(s), overlap-free: {}",
            args.input.display(),
            mesh.mode,
            mesh.quads.len(),
            mesh.quad_coverage(),
            mesh.loop_count,
            mesh.boundary_edges,
            mesh.mean_edge_mm,
            mesh.surface_distance_mean_mm,
            mesh.surface_distance_max_mm,
            mesh.field_alignment_deg,
            mesh.uv_layout.island_count,
            if overlap.overlap_free { "yes" } else { "no" }
        )?;
        if let Some(out) = &args.out {
            writeln!(stdout, "Wrote {}", out.display())?;
        }
    }
    Ok(())
}

fn edit_rig_doc(
    input: &std::path::Path,
    output: Option<&std::path::Path>,
    edit: impl FnOnce(&mut muslin_core::RigData) -> Result<String>,
) -> Result<String> {
    let mut doc = load_rig_doc(input)?;
    ensure_rig_doc(&mut doc)?;
    let message = match &mut doc {
        RigDoc::Result(result) => {
            let rig = result.rig.as_mut().expect("rig ensured");
            let message = edit(rig)?;
            result.validate()?;
            message
        }
        RigDoc::Rig(rig) => {
            let message = edit(rig)?;
            rig.validate(rig.vertex_joints.len())?;
            message
        }
    };
    let output = output.unwrap_or(input);
    let text = match &doc {
        RigDoc::Result(result) => serde_json::to_string_pretty(result)?,
        RigDoc::Rig(rig) => serde_json::to_string_pretty(rig)?,
    };
    std::fs::write(output, text)
        .with_context(|| format!("writing rig file {}", output.display()))?;
    Ok(message)
}
