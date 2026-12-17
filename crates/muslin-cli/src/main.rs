//! `muslin` binary entry point.

mod batch;
mod cli;
mod ops;

use anyhow::{Context, Result};
use cli::{Cli, Command};
use muslin_core::Pattern;
use muslin_mcp::McpServer;
use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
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
            let config = args.sim_config();
            config.validate()?;
            let outputs = ops::SimOutputs {
                save_result: args.save_result.clone(),
                summary: args.summary.clone(),
                obj: args.obj.clone(),
                preview: args.preview.clone(),
            };
            let (_result, report) = ops::simulate_pattern(&pattern, &config, &outputs)?;
            for line in ops::simulation_lines(&report) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::Export(args) => {
            let outcome = ops::export_result_file(&args.input, &args.obj)?;
            writeln!(
                stdout,
                "Exported OBJ: {} ({} vertices, {} triangles, {} bytes)",
                args.obj.display(),
                outcome.vertices,
                outcome.triangles,
                outcome.bytes
            )?;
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
            let settings = muslin_render::RenderSettings {
                width: args.width,
                height: args.height,
                camera: muslin_render::Camera {
                    yaw_deg: args.yaw,
                    pitch_deg: args.pitch,
                    distance_m: args.distance,
                    target_m: [0.0, args.target_y, 0.0],
                    fov_deg: args.fov,
                },
                show_avatar: !args.no_avatar,
                show_floor: !args.no_floor,
            };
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
            };
            let summary = ops::edit_pattern_file(&args.input, args.output.as_deref(), |pattern| {
                muslin_core::add_sewing(pattern, relation.clone()).map(|_| ())
            })?;
            writeln!(
                stdout,
                "Added sewing '{}': {}.{} -> {}.{}",
                args.id, args.piece_a, args.seam_a, args.piece_b, args.seam_b
            )?;
            for line in ops::pattern_lines(&summary) {
                writeln!(stdout, "{line}")?;
            }
        }
        Command::Batch(args) => {
            batch::run_script(&args.script, &mut stdout)?;
        }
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
