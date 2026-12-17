//! Batch script runner.
//!
//! One command per line, whitespace separated, with quoted values and `#` comments.
//! Commands: `new`, `open`, `save`, `simulate`, `export`, `render`, `status`.

use crate::ops::{self, SimOutputs};
use anyhow::{anyhow, bail, Context, Result};
use muslin_core::templates::create_pattern;
use muslin_core::{Pattern, SimConfig, SimulationResult, TemplateKind};
use std::collections::BTreeMap;
use std::fmt::Display;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::str::FromStr;

#[derive(Default)]
struct BatchState {
    pattern: Option<Pattern>,
    source: Option<PathBuf>,
    last_result: Option<SimulationResult>,
}

/// Tokenise one batch line. Returns an empty vector for blank or comment-only lines.
pub fn tokenize(line: &str) -> std::result::Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    let mut quote: Option<char> = None;
    let mut in_token = false;

    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else if c == '\\' && q == '"' {
                if let Some(next) = chars.next() {
                    current.push(next);
                } else {
                    return Err("backslash at end of line".to_owned());
                }
            } else {
                current.push(c);
            }
            continue;
        }
        match c {
            '#' => break,
            '"' | '\'' => {
                quote = Some(c);
                in_token = true;
            }
            '\\' => {
                if let Some(next) = chars.next() {
                    current.push(next);
                    in_token = true;
                } else {
                    return Err("backslash at end of line".to_owned());
                }
            }
            c if c.is_whitespace() => {
                if in_token {
                    tokens.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            _ => {
                current.push(c);
                in_token = true;
            }
        }
    }
    if quote.is_some() {
        return Err("unterminated quote".to_owned());
    }
    if in_token {
        tokens.push(current);
    }
    Ok(tokens)
}

/// Run a batch script file and write progress lines to `out`.
pub fn run_script(script_path: &Path, out: &mut dyn Write) -> Result<()> {
    let text = fs::read_to_string(script_path)
        .with_context(|| format!("reading batch script {}", script_path.display()))?;
    run_script_text(&text, out).with_context(|| format!("batch script {}", script_path.display()))
}

/// Run batch script text and write progress lines to `out`.
pub fn run_script_text(text: &str, out: &mut dyn Write) -> Result<()> {
    let mut state = BatchState::default();
    for (index, raw_line) in text.lines().enumerate() {
        let line_number = index + 1;
        let tokens = tokenize(raw_line).map_err(|msg| anyhow!("line {line_number}: {msg}"))?;
        let Some((command, args)) = tokens.split_first() else {
            continue;
        };
        let lines = state
            .execute(command, args)
            .with_context(|| format!("line {line_number}: {command}"))?;
        for (line_index, line) in lines.iter().enumerate() {
            if line_index == 0 {
                writeln!(out, "[{line_number}] {line}")?;
            } else {
                writeln!(out, "        {line}")?;
            }
        }
    }
    Ok(())
}

fn split_args(args: &[String]) -> (Vec<&str>, BTreeMap<String, String>) {
    let mut positional = Vec::new();
    let mut options = BTreeMap::new();
    for arg in args {
        if let Some((key, value)) = arg.split_once('=') {
            options.insert(key.to_ascii_lowercase(), value.to_owned());
        } else {
            positional.push(arg.as_str());
        }
    }
    (positional, options)
}

fn parse_value<T: FromStr>(key: &str, value: &str) -> Result<T>
where
    T::Err: Display,
{
    value
        .parse::<T>()
        .map_err(|err| anyhow!("invalid value '{value}' for '{key}': {err}"))
}

fn parse_bool(key: &str, value: &str) -> Result<bool> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Ok(true),
        "false" | "0" | "no" => Ok(false),
        _ => bail!("invalid value '{value}' for '{key}' (expected true or false)"),
    }
}

fn ensure_allowed(options: &BTreeMap<String, String>, allowed: &[&str]) -> Result<()> {
    for key in options.keys() {
        if !allowed.contains(&key.as_str()) {
            bail!("unknown option '{key}' (allowed: {})", allowed.join(", "));
        }
    }
    Ok(())
}

fn take_path(options: &BTreeMap<String, String>, key: &str) -> Result<Option<PathBuf>> {
    match options.get(key) {
        Some(value) if value.trim().is_empty() => bail!("option '{key}' must not be empty"),
        Some(value) => Ok(Some(PathBuf::from(value))),
        None => Ok(None),
    }
}

impl BatchState {
    fn execute(&mut self, command: &str, args: &[String]) -> Result<Vec<String>> {
        let (positional, options) = split_args(args);
        match command {
            "new" => self.new_pattern(&positional, &options),
            "open" => self.open_pattern(&positional, &options),
            "save" => self.save_pattern(&positional, &options),
            "simulate" => self.simulate(&positional, &options),
            "export" => self.export(&positional, &options),
            "render" => self.render(&positional, &options),
            "status" => self.status(&positional, &options),
            other => bail!("unknown command '{other}'"),
        }
    }

    fn new_pattern(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["template", "name", "force"])?;
        if positional.len() != 1 {
            bail!("usage: new <output.muslin> [template=drape|panel|tshirt] [name=\"...\"] [force=true]");
        }
        let output = PathBuf::from(positional[0]);
        let template = match options.get("template") {
            Some(value) => value
                .parse::<TemplateKind>()
                .map_err(|err| anyhow!(err.to_string()))?,
            None => TemplateKind::Drape,
        };
        let force = match options.get("force") {
            Some(value) => parse_bool("force", value)?,
            None => false,
        };
        if output.exists() && !force {
            bail!(
                "refusing to overwrite existing file {} (add force=true to overwrite)",
                output.display()
            );
        }
        let pattern = create_pattern(template, options.get("name").map(String::as_str));
        pattern
            .save(&output)
            .with_context(|| format!("writing pattern to {}", output.display()))?;
        let summary = pattern.summary()?;
        let mut lines = vec![format!(
            "Created {} from template '{}'",
            output.display(),
            template
        )];
        lines.extend(ops::pattern_lines(&summary));
        self.pattern = Some(pattern);
        self.source = Some(output);
        self.last_result = None;
        Ok(lines)
    }

    fn open_pattern(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &[])?;
        if positional.len() != 1 {
            bail!("usage: open <input.muslin>");
        }
        let path = PathBuf::from(positional[0]);
        let pattern =
            Pattern::load(&path).with_context(|| format!("loading pattern {}", path.display()))?;
        let summary = pattern.summary()?;
        let mut lines = vec![format!("Opened {}", path.display())];
        lines.extend(ops::pattern_lines(&summary));
        self.pattern = Some(pattern);
        self.source = Some(path);
        Ok(lines)
    }

    fn save_pattern(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &[])?;
        if positional.len() != 1 {
            bail!("usage: save <output.muslin>");
        }
        let path = PathBuf::from(positional[0]);
        let pattern = self
            .pattern
            .as_ref()
            .ok_or_else(|| anyhow!("no pattern is loaded; run new or open first"))?;
        pattern
            .save(&path)
            .with_context(|| format!("saving pattern to {}", path.display()))?;
        let summary = pattern.summary()?;
        self.source = Some(path.clone());
        Ok(vec![format!(
            "Saved {} ({} pieces, {} sewing relations)",
            path.display(),
            summary.piece_count,
            summary.sewing_count
        )])
    }

    fn simulate(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        if !positional.is_empty() {
            bail!("simulate takes key=value options only");
        }
        ensure_allowed(
            options,
            &[
                "steps",
                "spacing",
                "substeps",
                "iterations",
                "friction",
                "bend_stiffness",
                "drop_height",
                "save_result",
                "summary",
                "obj",
                "preview",
            ],
        )?;
        let pattern = self
            .pattern
            .as_ref()
            .ok_or_else(|| anyhow!("no pattern is loaded; run new or open first"))?;
        let mut config = SimConfig::default();
        if let Some(value) = options.get("steps") {
            config.steps = parse_value("steps", value)?;
        }
        if let Some(value) = options.get("spacing") {
            config.spacing_mm = parse_value("spacing", value)?;
        }
        if let Some(value) = options.get("substeps") {
            config.substeps = parse_value("substeps", value)?;
        }
        if let Some(value) = options.get("iterations") {
            config.iterations = parse_value("iterations", value)?;
        }
        if let Some(value) = options.get("friction") {
            config.friction = parse_value("friction", value)?;
        }
        if let Some(value) = options.get("bend_stiffness") {
            config.bend_stiffness = parse_value("bend_stiffness", value)?;
        }
        if let Some(value) = options.get("drop_height") {
            config.drop_height_m = parse_value("drop_height", value)?;
        }
        config.validate()?;
        let outputs = SimOutputs {
            save_result: take_path(options, "save_result")?,
            summary: take_path(options, "summary")?,
            obj: take_path(options, "obj")?,
            preview: take_path(options, "preview")?,
        };
        let (result, report) = ops::simulate_pattern(pattern, &config, &outputs)?;
        let lines = ops::simulation_lines(&report);
        self.last_result = Some(result);
        Ok(lines)
    }

    fn export(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &[])?;
        if positional.len() != 2 {
            bail!("usage: export <result.sim.json> <output.obj>");
        }
        let input = PathBuf::from(positional[0]);
        let obj = PathBuf::from(positional[1]);
        let outcome = ops::export_result_file(&input, &obj)?;
        Ok(vec![format!(
            "Exported {} ({} vertices, {} triangles, {} bytes)",
            obj.display(),
            outcome.vertices,
            outcome.triangles,
            outcome.bytes
        )])
    }

    fn render(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["width", "height"])?;
        if positional.len() != 2 {
            bail!("usage: render <result.sim.json> <output.svg> [width=1200] [height=800]");
        }
        let width = match options.get("width") {
            Some(value) => parse_value("width", value)?,
            None => 1200,
        };
        let height = match options.get("height") {
            Some(value) => parse_value("height", value)?,
            None => 800,
        };
        let input = PathBuf::from(positional[0]);
        let svg = PathBuf::from(positional[1]);
        let outcome = ops::render_result_file(&input, &svg, width, height)?;
        Ok(vec![format!(
            "Rendered {} ({} x {}, {} bytes)",
            svg.display(),
            outcome.width,
            outcome.height,
            outcome.bytes
        )])
    }

    fn status(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &[])?;
        if !positional.is_empty() {
            bail!("usage: status");
        }
        let pattern_line = match &self.pattern {
            Some(pattern) => {
                let summary = pattern.summary()?;
                format!(
                    "pattern '{}' with {} pieces and {} sewing relations{}",
                    summary.name,
                    summary.piece_count,
                    summary.sewing_count,
                    self.source
                        .as_ref()
                        .map(|p| format!(" from {}", p.display()))
                        .unwrap_or_default()
                )
            }
            None => "no pattern loaded".to_owned(),
        };
        let sim_line = match &self.last_result {
            Some(result) => format!(
                "last simulation in this batch: {} steps, {} particles, {} ground contacts",
                result.summary.step_count,
                result.summary.particle_count,
                result.summary.ground_contact_particle_count
            ),
            None => "no simulation in this batch".to_owned(),
        };
        Ok(vec![format!("{pattern_line}; {sim_line}")])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizer_handles_quotes_comments_and_escapes() {
        assert_eq!(
            tokenize(r#"new out.muslin template=drape name="Two panel drape" # comment"#).unwrap(),
            vec![
                "new",
                "out.muslin",
                "template=drape",
                "name=Two panel drape"
            ]
        );
        assert_eq!(
            tokenize(r#"simulate summary="a b.json" name='x y'"#).unwrap(),
            vec!["simulate", "summary=a b.json", "name=x y"]
        );
        assert_eq!(
            tokenize("   # only a comment").unwrap(),
            Vec::<String>::new()
        );
        assert_eq!(tokenize("").unwrap(), Vec::<String>::new());
        assert!(tokenize("open \"unterminated").is_err());
        assert_eq!(
            tokenize(r#"open a\ b.muslin"#).unwrap(),
            vec!["open", "a b.muslin"]
        );
    }

    #[test]
    fn unknown_command_and_unknown_option_fail() {
        let mut out = Vec::new();
        let err = run_script_text("teleport\n", &mut out).unwrap_err();
        let err = format!("{err:#}");
        assert!(err.contains("unknown command 'teleport'"), "{err}");
        let err = run_script_text("status nope=1\n", &mut out).unwrap_err();
        let err = format!("{err:#}");
        assert!(err.contains("unknown option 'nope'"), "{err}");
        let err = run_script_text("status nope\n", &mut out).unwrap_err();
        let err = format!("{err:#}");
        assert!(err.contains("usage: status"), "{err}");
        let err = run_script_text("status\nsimulate\n", &mut out).unwrap_err();
        let err = format!("{err:#}");
        assert!(err.contains("no pattern is loaded"), "{err}");
    }
}
