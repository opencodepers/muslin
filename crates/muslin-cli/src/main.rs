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
