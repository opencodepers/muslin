//! Pattern import for SVG and ASCII DXF files.
//!
//! Each closed outline becomes one pattern piece. Holes are closed cut-line loops stored as
//! [`InternalLineKind::Hole`] internal lines, grain lines become [`InternalLineKind::Grainline`]
//! internal lines, and matching piece edges (same length within 0.5 mm) become seam lines with
//! [`crate::pattern::SewingRelation`] entries. All geometry is converted to millimetres.

use crate::error::{MuslinError, Result};
use crate::math::Vec2;
use crate::pattern::{
    BezierPath, InternalLine, InternalLineKind, NotchKind, PathSegment, Pattern, PatternAnnotation,
    PatternPiece, Pleat, SeamAllowanceRule, SeamLine, SeamRef, SegmentGeometry, SewingRelation,
    UNITS_MM,
};
use crate::pattern_export::{scale_pattern_geometry, xml_unescape};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

/// Supported pattern source formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatternFormat {
    /// SVG with closed paths, polygons, hole paths, and grain lines.
    Svg,
    /// ASCII DXF with closed LWPOLYLINE/POLYLINE outlines, and HOLE / GRAIN layers.
    Dxf,
}

impl PatternFormat {
    /// Identifier used in files, CLI, and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Dxf => "dxf",
        }
    }

    /// Detect the format from a path extension.
    pub fn from_path(path: &Path) -> Option<Self> {
        match path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("svg") => Some(Self::Svg),
            Some("dxf") => Some(Self::Dxf),
            _ => None,
        }
    }
}

/// Options for [`import_pattern_str`] and [`import_pattern_file`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PatternImportOptions {
    /// Multiplier applied after the file's own unit conversion.
    pub scale: f64,
    /// Collision layer assigned to imported pieces.
    pub layer: i32,
    /// Find matching piece edges and create seam lines plus sewing relations.
    pub sew_matching_edges: bool,
}

impl Default for PatternImportOptions {
    fn default() -> Self {
        Self {
            scale: 1.0,
            layer: 0,
            sew_matching_edges: true,
        }
    }
}

impl PatternImportOptions {
    /// Validate option values.
    pub fn validate(&self) -> Result<()> {
        if !self.scale.is_finite() || self.scale <= 0.0 || self.scale > 1000.0 {
            return Err(MuslinError::InvalidPattern(
                "pattern import scale must be finite and in (0, 1000]".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Measured summary of one pattern import.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatternImportReport {
    /// Source format.
    pub format: String,
    /// Source unit detected in the file.
    pub source_units: String,
    /// Effective millimetres per source unit.
    pub mm_per_unit: f64,
    /// Imported piece count.
    pub piece_count: usize,
    /// Imported hole count (closed hole cut lines).
    pub hole_count: usize,
    /// Imported grain line count.
    pub grainline_count: usize,
    /// Imported notch count.
    pub notch_count: usize,
    /// Imported seam allowance rule count (piece default and per-edge rules).
    pub seam_allowance_count: usize,
    /// Seam lines created from matching piece edges.
    pub seam_count: usize,
    /// Sewing relations created from matching piece edges.
    pub sewing_relation_count: usize,
    /// Metadata present in the file that this importer ignores, as stable labels
    /// (for example `SVG element text` or `DXF layer MUSLIN_SEAM`), sorted.
    #[serde(default)]
    pub ignored_metadata: Vec<String>,
    /// Every geometry approximation made during import (for example DXF bulge arcs
    /// and SPLINE curves), with the point count and stated tolerance.
    #[serde(default)]
    pub approximations: Vec<String>,
    /// Every refused DXF construct (missing blocks, unsupported entities, multiple
    /// insert arrays), with the reason. A refusal never drops input silently.
    #[serde(default)]
    pub refusals: Vec<String>,
    /// Named text annotations imported from the file (DXF TEXT/MTEXT).
    #[serde(default)]
    pub annotation_count: usize,
    #[serde(default)]
    pub annotations: Vec<PatternAnnotation>,
    /// Wall-clock import time measured inside the importer, in milliseconds.
    pub elapsed_ms: f64,
}

#[derive(Clone, Debug)]
enum RawRole {
    Piece,
    Hole {
        piece_ref: Option<String>,
    },
    Grain {
        piece_ref: Option<String>,
    },
    Notch {
        id: Option<String>,
        piece_ref: Option<String>,
        segment: Option<String>,
        t: f64,
        kind: NotchKind,
        depth_mm: f64,
        label: Option<String>,
    },
    Allowance {
        piece_ref: Option<String>,
        segment: Option<String>,
        mm: f64,
        edges: Vec<(String, f64)>,
    },
}

#[derive(Clone, Debug)]
struct RawShape {
    name: String,
    role: RawRole,
    points: Vec<Vec2>,
}

#[derive(Clone, Debug)]
struct RawFile {
    source_units: String,
    mm_per_unit: f64,
    shapes: Vec<RawShape>,
    approximations: Vec<String>,
    refusals: Vec<String>,
    annotations: Vec<PatternAnnotation>,
}

/// Import an SVG or DXF file from disk.
pub fn import_pattern_file(
    path: &Path,
    options: &PatternImportOptions,
) -> Result<(Pattern, PatternImportReport)> {
    options.validate()?;
    let format = PatternFormat::from_path(path).ok_or_else(|| {
        MuslinError::InvalidPattern(format!(
            "unsupported pattern file '{}' (expected .svg or .dxf)",
            path.display()
        ))
    })?;
    let text = fs::read_to_string(path).map_err(|err| {
        MuslinError::InvalidPattern(format!(
            "could not read pattern file '{}': {err}",
            path.display()
        ))
    })?;
    let name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.trim().is_empty())
        .unwrap_or("imported_pattern");
    import_pattern_str(&text, name, format, options)
}

/// Import SVG or DXF pattern text.
pub fn import_pattern_str(
    source: &str,
    name: &str,
    format: PatternFormat,
    options: &PatternImportOptions,
) -> Result<(Pattern, PatternImportReport)> {
    #[cfg(not(target_arch = "wasm32"))]
    let started = Instant::now();
    #[cfg(not(target_arch = "wasm32"))]
    let elapsed_ms = || started.elapsed().as_secs_f64() * 1000.0;
    #[cfg(target_arch = "wasm32")]
    let elapsed_ms = || 0.0_f64;
    options.validate()?;
    // Exported Muslin files carry the full pattern JSON as metadata; restore it exactly.
    let metadata = match format {
        PatternFormat::Svg => extract_svg_metadata(source),
        PatternFormat::Dxf => extract_dxf_metadata(source),
    };
    if let Some(json) = metadata {
        let mut pattern: Pattern = serde_json::from_str(&json).map_err(|err| {
            import_error(format!(
                "could not read embedded Muslin pattern metadata: {err}"
            ))
        })?;
        finalize_metadata_pattern(&mut pattern, name, options)?;
        let ignored = ignored_metadata(source, format);
        let elapsed = elapsed_ms();
        return Ok((
            pattern.clone(),
            import_report(
                &pattern,
                format,
                "mm",
                options.scale,
                elapsed,
                ignored,
                Vec::new(),
                Vec::new(),
            ),
        ));
    }
    if format == PatternFormat::Svg && source.contains("muslin-piece") {
        let mut pattern = parse_muslin_svg_pattern(source, name, options)?;
        finalize_metadata_pattern(&mut pattern, name, options)?;
        let ignored = ignored_metadata(source, format);
        let elapsed = elapsed_ms();
        return Ok((
            pattern.clone(),
            import_report(
                &pattern,
                format,
                "mm",
                options.scale,
                elapsed,
                ignored,
                Vec::new(),
                Vec::new(),
            ),
        ));
    }
    let raw = match format {
        PatternFormat::Svg => parse_svg(source)?,
        PatternFormat::Dxf => parse_dxf(source)?,
    };
    let scale = raw.mm_per_unit * options.scale;
    let pattern = build_pattern(name, &raw, scale, options)?;
    pattern.validate()?;
    let ignored = ignored_metadata(source, format);
    let elapsed = elapsed_ms();
    Ok((
        pattern.clone(),
        import_report(
            &pattern,
            format,
            &raw.source_units,
            scale,
            elapsed,
            ignored,
            raw.approximations.clone(),
            raw.refusals.clone(),
        ),
    ))
}

#[allow(clippy::too_many_arguments)]
fn import_report(
    pattern: &Pattern,
    format: PatternFormat,
    source_units: &str,
    mm_per_unit: f64,
    elapsed_ms: f64,
    ignored_metadata: Vec<String>,
    approximations: Vec<String>,
    refusals: Vec<String>,
) -> PatternImportReport {
    let hole_count = pattern
        .pieces
        .iter()
        .flat_map(|piece| piece.internal_lines.iter())
        .filter(|line| line.kind == InternalLineKind::Hole)
        .count();
    let grainline_count = pattern
        .pieces
        .iter()
        .flat_map(|piece| piece.internal_lines.iter())
        .filter(|line| line.kind == InternalLineKind::Grainline)
        .count();
    let seam_count = pattern
        .pieces
        .iter()
        .map(|piece| piece.seam_lines.len())
        .sum();
    PatternImportReport {
        format: format.as_str().to_owned(),
        source_units: source_units.to_owned(),
        mm_per_unit,
        piece_count: pattern.pieces.len(),
        hole_count,
        grainline_count,
        notch_count: pattern.notches.len(),
        seam_allowance_count: pattern.seam_allowances.len(),
        seam_count,
        sewing_relation_count: pattern.sewing.len(),
        ignored_metadata,
        approximations,
        refusals,
        annotation_count: pattern.annotations.len(),
        annotations: pattern.annotations.clone(),
        elapsed_ms,
    }
}

fn finalize_metadata_pattern(
    pattern: &mut Pattern,
    name: &str,
    options: &PatternImportOptions,
) -> Result<()> {
    pattern.name = name.to_owned();
    pattern.schema_version = crate::pattern::SCHEMA_VERSION;
    pattern.units = UNITS_MM.to_owned();
    scale_pattern_geometry(pattern, options.scale);
    if options.layer != 0 {
        for piece in &mut pattern.pieces {
            piece.layer = options.layer;
        }
    }
    pattern.validate()?;
    Ok(())
}

fn extract_svg_metadata(source: &str) -> Option<String> {
    let marker = "id=\"muslin-pattern-json\"";
    let start = source.find("<metadata")?;
    let open_end = source[start..].find('>')? + start;
    let open_tag = &source[start..=open_end];
    if !open_tag.contains(marker) {
        return None;
    }
    let body_start = open_end + 1;
    let body_end = source[body_start..].find("</metadata>")? + body_start;
    Some(xml_unescape(source[body_start..body_end].trim()))
}

fn extract_dxf_metadata(source: &str) -> Option<String> {
    let lines: Vec<&str> = source.lines().collect();
    let mut started = false;
    let mut json = String::new();
    let mut i = 0usize;
    while i + 1 < lines.len() {
        if lines[i].trim() == "999" {
            let value = lines[i + 1].trim();
            if value == "MUSLIN_JSON:" {
                started = true;
            } else if let Some(rest) = value.strip_prefix("MUSLIN_JSON+:") {
                if started {
                    json.push_str(rest);
                }
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    if started {
        Some(json)
    } else {
        None
    }
}

/// Fallback parser for exported SVGs whose embedded metadata was stripped: rebuilds pieces,
/// internal lines, darts, and pleats from `muslin-*` classes and `data-*` attributes.
fn parse_muslin_svg_pattern(
    source: &str,
    name: &str,
    options: &PatternImportOptions,
) -> Result<Pattern> {
    let mut pieces: Vec<PatternPiece> = Vec::new();
    let mut darts: Vec<(String, InternalLine)> = Vec::new();
    let mut pleats: Vec<Pleat> = Vec::new();
    let mut notches: Vec<crate::pattern::Notch> = Vec::new();
    let mut allowances: Vec<SeamAllowanceRule> = Vec::new();
    let mut annotations: Vec<PatternAnnotation> = Vec::new();
    let mut index = 0usize;
    let mut seg_counter = 0usize;
    while let Some(rel) = source[index..].find("<path") {
        let start = index + rel;
        let Some(end_rel) = source[start..].find('>') else {
            break;
        };
        let end = start + end_rel;
        let tag = source[start..end].trim();
        let tag = tag.trim_start_matches('<').trim_end_matches('/').trim();
        index = end + 1;
        let name_end = tag.find(char::is_whitespace).unwrap_or(tag.len());
        let attrs = parse_attrs(&tag[name_end..]);
        let class = attr_lower(&attrs, "class");
        let piece_id = attrs.get("data-piece-id").cloned().unwrap_or_default();
        match class.as_str() {
            "muslin-piece" => {
                let d = attrs.get("d").map(String::as_str).unwrap_or("");
                let points = parse_svg_path(d)?;
                if points.len() < 3 {
                    continue;
                }
                let outline = polygon_path(&points, &mut seg_counter)?;
                let id = if piece_id.trim().is_empty() {
                    format!("piece_{}", pieces.len() + 1)
                } else {
                    piece_id
                };
                let piece_name = attrs
                    .get("data-piece-name")
                    .cloned()
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or_else(|| id.clone());
                let layer = attrs
                    .get("data-layer")
                    .and_then(|value| value.trim().parse::<i32>().ok())
                    .unwrap_or(options.layer);
                pieces.push(PatternPiece {
                    id,
                    name: piece_name,
                    layer,
                    outline,
                    seam_lines: Vec::new(),
                    internal_lines: Vec::new(),
                });
            }
            "muslin-internal" => {
                let d = attrs.get("d").map(String::as_str).unwrap_or("");
                let points = parse_svg_path(d)?;
                if points.len() < 2 {
                    continue;
                }
                let Some(piece) = pieces.iter_mut().find(|piece| piece.id == piece_id) else {
                    continue;
                };
                let kind = match attr_lower(&attrs, "data-kind").as_str() {
                    "grainline" | "grain" => InternalLineKind::Grainline,
                    "hole" => InternalLineKind::Hole,
                    "dart" => InternalLineKind::Dart,
                    _ => InternalLineKind::Guide,
                };
                let closed = attr_lower(&attrs, "data-kind") == "hole";
                let mut segments = Vec::new();
                for (i, point) in points.iter().skip(1).enumerate() {
                    segments.push(PathSegment {
                        id: format!("n{i}"),
                        geometry: SegmentGeometry::Line { to: *point },
                    });
                }
                if closed {
                    segments.push(PathSegment {
                        id: "close".to_owned(),
                        geometry: SegmentGeometry::Line { to: points[0] },
                    });
                }
                let line_id = attrs
                    .get("data-line-id")
                    .cloned()
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or_else(|| {
                        unique_internal_id(
                            piece,
                            &format!("line_{}", piece.internal_lines.len() + 1),
                        )
                    });
                let line_name = attrs
                    .get("data-line-name")
                    .cloned()
                    .unwrap_or_else(|| line_id.clone());
                piece.internal_lines.push(InternalLine {
                    id: line_id,
                    name: line_name,
                    kind,
                    path: BezierPath {
                        start: points[0],
                        segments,
                        closed,
                    },
                    dart: None,
                });
            }
            "muslin-dart" => {
                if let Some(json) = attrs.get("data-json") {
                    if let Ok(line) = serde_json::from_str::<InternalLine>(&xml_unescape(json)) {
                        darts.push((piece_id.clone(), line));
                    }
                }
            }
            "muslin-pleat" => {
                if let Some(json) = attrs.get("data-json") {
                    if let Ok(pleat) = serde_json::from_str::<Pleat>(&xml_unescape(json)) {
                        pleats.push(pleat);
                    }
                }
            }
            "muslin-notch" => {
                let kind = attrs
                    .get("data-kind")
                    .and_then(|value| value.parse::<NotchKind>().ok())
                    .unwrap_or_default();
                let t = attrs
                    .get("data-t")
                    .and_then(|value| value.trim().parse::<f64>().ok())
                    .unwrap_or(0.5);
                let depth_mm = attrs
                    .get("data-depth-mm")
                    .and_then(|value| value.trim().parse::<f64>().ok())
                    .unwrap_or(8.0);
                if !piece_id.is_empty() {
                    notches.push(crate::pattern::Notch {
                        id: attrs
                            .get("data-notch-id")
                            .cloned()
                            .filter(|value| !value.trim().is_empty())
                            .unwrap_or_else(|| format!("notch-{}", notches.len() + 1)),
                        piece: piece_id,
                        segment: attrs.get("data-segment-id").cloned().unwrap_or_default(),
                        t,
                        kind,
                        depth_mm,
                        label: attrs
                            .get("data-label")
                            .cloned()
                            .filter(|value| !value.trim().is_empty()),
                    });
                }
            }
            "muslin-seam-allowance" => {
                let mm = attrs
                    .get("data-allowance-mm")
                    .and_then(|value| value.trim().parse::<f64>().ok())
                    .unwrap_or(0.0);
                if !piece_id.is_empty() && mm > 0.0 {
                    allowances.push(SeamAllowanceRule {
                        piece: piece_id.clone(),
                        segment: None,
                        allow_mm: mm,
                    });
                }
                for (segment, allow_mm) in
                    parse_edge_allowances(attrs.get("data-edge-allowances").map(String::as_str))
                {
                    if !piece_id.is_empty() {
                        allowances.push(SeamAllowanceRule {
                            piece: piece_id.clone(),
                            segment: Some(segment),
                            allow_mm,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    if pieces.is_empty() {
        return Err(import_error(format!(
            "pattern '{}' has no closed outline pieces",
            name
        )));
    }
    // Muslin SVG `<text class="muslin-annotation">` elements restore pattern annotations.
    let mut cursor = 0usize;
    while let Some(rel) = source[cursor..].find("<text") {
        let start = cursor + rel;
        let Some(end_rel) = source[start..].find('>') else {
            break;
        };
        let end = start + end_rel;
        let raw_tag = source[start..end].trim();
        let self_closing = raw_tag.ends_with('/');
        let tag = raw_tag.trim_start_matches('<').trim_end_matches('/').trim();
        let body_start = end + 1;
        cursor = body_start;
        let name_end = tag.find(char::is_whitespace).unwrap_or(tag.len());
        let attrs = parse_attrs(&tag[name_end..]);
        let is_annotation = attrs
            .get("class")
            .map(|class| {
                class
                    .split_whitespace()
                    .any(|part| part.eq_ignore_ascii_case("muslin-annotation"))
            })
            .unwrap_or(false);
        if !is_annotation || self_closing {
            continue;
        }
        let body_end = source[body_start..]
            .find("</text>")
            .map(|rel| body_start + rel)
            .unwrap_or(body_start);
        let text = xml_unescape(source[body_start..body_end].trim());
        cursor = source[body_end..]
            .find('>')
            .map(|rel| body_end + rel + 1)
            .unwrap_or(body_end);
        let x = attrs
            .get("x")
            .and_then(|value| value.trim().parse::<f64>().ok())
            .unwrap_or(0.0);
        let y = attrs
            .get("y")
            .and_then(|value| value.trim().parse::<f64>().ok())
            .unwrap_or(0.0);
        let id = attrs
            .get("data-annotation-id")
            .map(|value| xml_unescape(value))
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| format!("annotation-{}", annotations.len() + 1));
        let annotation_name = attrs
            .get("data-annotation-name")
            .map(|value| xml_unescape(value))
            .unwrap_or_default();
        let layer = attrs
            .get("data-layer")
            .map(|value| xml_unescape(value))
            .unwrap_or_default();
        annotations.push(PatternAnnotation {
            id,
            name: annotation_name,
            text,
            position_mm: Vec2::new(x, y),
            layer,
        });
    }
    for (piece_id, line) in darts {
        if let Some(piece) = pieces.iter_mut().find(|piece| piece.id == piece_id) {
            if piece
                .internal_lines
                .iter()
                .all(|existing| existing.id != line.id)
            {
                piece.internal_lines.push(line);
            }
        }
    }
    Ok(Pattern {
        schema_version: crate::pattern::SCHEMA_VERSION,
        units: UNITS_MM.to_owned(),
        name: name.to_owned(),
        pieces,
        sewing: Vec::new(),
        pins: Vec::new(),
        tacks: Vec::new(),
        pleats,
        trims: Vec::new(),
        buttonholes: Vec::new(),

        notches,
        seam_allowances: allowances,
        uv_edit: None,
        annotations,
    })
}

fn parse_edge_allowances(text: Option<&str>) -> Vec<(String, f64)> {
    let Some(text) = text else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in text.split(',') {
        let mut parts = item.splitn(2, ':');
        let (Some(segment), Some(mm)) = (parts.next(), parts.next()) else {
            continue;
        };
        let segment = segment.trim();
        let Ok(mm) = mm.trim().parse::<f64>() else {
            continue;
        };
        if !segment.is_empty() && mm.is_finite() && mm > 0.0 {
            out.push((segment.to_owned(), mm));
        }
    }
    out
}

fn import_error(message: impl Into<String>) -> MuslinError {
    MuslinError::InvalidPattern(message.into())
}

type PendingAllowance = (
    Option<String>,
    Option<String>,
    f64,
    Vec<(String, f64)>,
    Vec<Vec2>,
);
type PendingNotch = (
    Option<String>,
    Option<String>,
    Option<String>,
    f64,
    NotchKind,
    f64,
    Option<String>,
    Vec<Vec2>,
);

fn build_pattern(
    name: &str,
    raw: &RawFile,
    scale: f64,
    options: &PatternImportOptions,
) -> Result<Pattern> {
    let mut pieces: Vec<PatternPiece> = Vec::new();
    let mut pending_holes: Vec<(Option<String>, String, Vec<Vec2>)> = Vec::new();
    let mut pending_grains: Vec<(Option<String>, String, Vec<Vec2>)> = Vec::new();
    let mut pending_allowances: Vec<PendingAllowance> = Vec::new();
    let mut pending_notches: Vec<PendingNotch> = Vec::new();
    let mut piece_names: BTreeSet<String> = BTreeSet::new();
    let mut piece_index = 0usize;
    for shape in &raw.shapes {
        match shape.role {
            RawRole::Piece => {
                if shape.points.len() < 3 {
                    continue;
                }
                let points: Vec<Vec2> = shape.points.iter().map(|p| *p * scale).collect();
                let outline = polygon_path(&points, &mut 0)?;
                let mut id = if shape.name.trim().is_empty() {
                    format!("piece_{}", piece_index + 1)
                } else {
                    shape.name.clone()
                };
                if !piece_names.insert(id.clone()) {
                    id = format!("{id}_{}", piece_index + 1);
                    piece_names.insert(id.clone());
                }
                pieces.push(PatternPiece {
                    id,
                    name: if shape.name.trim().is_empty() {
                        format!("Piece {}", piece_index + 1)
                    } else {
                        shape.name.clone()
                    },
                    layer: options.layer,
                    outline,
                    seam_lines: Vec::new(),
                    internal_lines: Vec::new(),
                });
                piece_index += 1;
            }
            RawRole::Hole { ref piece_ref } => {
                if shape.points.len() >= 3 {
                    pending_holes.push((
                        piece_ref.clone(),
                        shape.name.clone(),
                        shape.points.iter().map(|p| *p * scale).collect(),
                    ));
                }
            }
            RawRole::Grain { ref piece_ref } => {
                if shape.points.len() >= 2 {
                    pending_grains.push((
                        piece_ref.clone(),
                        shape.name.clone(),
                        shape.points.iter().map(|p| *p * scale).collect(),
                    ));
                }
            }
            RawRole::Notch {
                ref id,
                ref piece_ref,
                ref segment,
                t,
                kind,
                depth_mm,
                ref label,
            } => {
                pending_notches.push((
                    id.clone(),
                    piece_ref.clone(),
                    segment.clone(),
                    t,
                    kind,
                    depth_mm * scale,
                    label.clone(),
                    shape.points.iter().map(|p| *p * scale).collect(),
                ));
            }
            RawRole::Allowance {
                ref piece_ref,
                ref segment,
                mm,
                ref edges,
            } => {
                pending_allowances.push((
                    piece_ref.clone(),
                    segment.clone(),
                    mm * scale,
                    edges
                        .iter()
                        .map(|(seg, value)| (seg.clone(), value * scale))
                        .collect(),
                    shape.points.iter().map(|p| *p * scale).collect(),
                ));
            }
        }
    }
    if pieces.is_empty() {
        return Err(import_error(format!(
            "pattern '{}' has no closed outline pieces",
            name
        )));
    }
    let mut seg_counter = 0usize;
    for (reference, shape_name, points) in pending_holes {
        let index = assign_piece(&pieces, reference.as_deref(), &points);
        let path = polygon_path(&points, &mut seg_counter)?;
        let piece = &mut pieces[index];
        let id = unique_internal_id(piece, &format!("hole_{}", piece.internal_lines.len() + 1));
        piece.internal_lines.push(InternalLine {
            id,
            name: if shape_name.trim().is_empty() {
                "Hole".to_owned()
            } else {
                shape_name
            },
            kind: InternalLineKind::Hole,
            path,
            dart: None,
        });
    }
    for (reference, shape_name, points) in pending_grains {
        let index = assign_piece(&pieces, reference.as_deref(), &points);
        let mut segments = Vec::new();
        for (i, point) in points.iter().skip(1).enumerate() {
            segments.push(PathSegment {
                id: format!("g{i}"),
                geometry: SegmentGeometry::Line { to: *point },
            });
        }
        let piece = &mut pieces[index];
        let id = unique_internal_id(piece, &format!("grain_{}", piece.internal_lines.len() + 1));
        piece.internal_lines.push(InternalLine {
            id,
            name: if shape_name.trim().is_empty() {
                "Grain line".to_owned()
            } else {
                shape_name
            },
            kind: InternalLineKind::Grainline,
            path: BezierPath {
                start: points[0],
                segments,
                closed: false,
            },
            dart: None,
        });
    }

    let mut sewing: Vec<SewingRelation> = Vec::new();
    if options.sew_matching_edges {
        find_matching_edges(&mut pieces, &mut sewing);
    }
    let mut pattern = Pattern {
        schema_version: crate::pattern::SCHEMA_VERSION,
        units: UNITS_MM.to_owned(),
        name: name.to_owned(),
        pieces,
        sewing,
        pins: Vec::new(),
        tacks: Vec::new(),
        pleats: Vec::new(),
        trims: Vec::new(),
        buttonholes: Vec::new(),

        notches: Vec::new(),
        seam_allowances: Vec::new(),
        uv_edit: None,
        annotations: Vec::new(),
    };
    for (index, annotation) in raw.annotations.iter().enumerate() {
        pattern.annotations.push(PatternAnnotation {
            id: annotation.id.clone(),
            name: annotation.name.clone(),
            text: annotation.text.clone(),
            position_mm: annotation.position_mm * scale,
            layer: annotation.layer.clone(),
        });
        let _ = index;
    }
    for (reference, segment, mm, edges, points) in pending_allowances {
        let index = assign_piece(&pattern.pieces, reference.as_deref(), &points);
        let piece_id = pattern.pieces[index].id.clone();
        if let Some(segment) = segment {
            crate::markings::set_edge_seam_allowance(&mut pattern, &piece_id, &segment, mm)?;
        } else {
            crate::markings::set_piece_seam_allowance(&mut pattern, &piece_id, mm)?;
        }
        for (edge, value) in edges {
            crate::markings::set_edge_seam_allowance(&mut pattern, &piece_id, &edge, value)?;
        }
    }
    let mut notch_ids: BTreeSet<String> = BTreeSet::new();
    for (id, reference, segment, t, kind, depth_mm, label, points) in pending_notches {
        let index = assign_piece(&pattern.pieces, reference.as_deref(), &points);
        let piece = &pattern.pieces[index];
        let piece_id = piece.id.clone();
        let segment = match segment.filter(|s| !s.trim().is_empty()) {
            Some(segment) => segment,
            None => piece
                .outline
                .segments
                .first()
                .map(|segment| segment.id.clone())
                .ok_or_else(|| import_error("notch must name an outline segment"))?,
        };
        let notch_id = id
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| format!("notch-{}", pattern.notches.len() + 1));
        if !notch_ids.insert(notch_id.clone()) {
            continue;
        }
        crate::markings::add_notch(
            &mut pattern,
            &piece_id,
            &segment,
            t,
            kind,
            depth_mm,
            label,
            Some(notch_id),
        )?;
    }
    Ok(pattern)
}

fn unique_internal_id(piece: &PatternPiece, base: &str) -> String {
    if !piece.internal_lines.iter().any(|line| line.id == base) {
        return base.to_owned();
    }
    let mut index = 2usize;
    loop {
        let candidate = format!("{base}_{index}");
        if !piece.internal_lines.iter().any(|line| line.id == candidate) {
            return candidate;
        }
        index += 1;
    }
}

fn assign_piece(pieces: &[PatternPiece], reference: Option<&str>, points: &[Vec2]) -> usize {
    if let Some(reference) = reference {
        let needle = reference.trim().to_ascii_lowercase();
        if !needle.is_empty() {
            if let Some((index, _)) = pieces.iter().enumerate().find(|(_, piece)| {
                piece.id.to_ascii_lowercase().contains(&needle)
                    || piece.name.to_ascii_lowercase().contains(&needle)
            }) {
                return index;
            }
        }
    }
    let centroid = centroid(points);
    pieces
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let da = distance_sq(&centroid, &piece_centroid(a));
            let db = distance_sq(&centroid, &piece_centroid(b));
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(index, _)| index)
        .unwrap_or(0)
}

fn centroid(points: &[Vec2]) -> Vec2 {
    if points.is_empty() {
        return Vec2::zero();
    }
    let mut sum = Vec2::zero();
    for p in points {
        sum.x += p.x;
        sum.y += p.y;
    }
    sum * (1.0 / points.len() as f64)
}

fn piece_centroid(piece: &PatternPiece) -> Vec2 {
    centroid(&piece.outline.flatten(1.0))
}

fn distance_sq(a: &Vec2, b: &Vec2) -> f64 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    dx * dx + dy * dy
}

fn polygon_path(points: &[Vec2], counter: &mut usize) -> Result<BezierPath> {
    let mut cleaned: Vec<Vec2> = Vec::new();
    for point in points {
        if !point.is_finite() {
            return Err(import_error("outline has a non-finite coordinate"));
        }
        if cleaned
            .last()
            .map(|prev: &Vec2| prev.distance(*point) > 1e-6)
            .unwrap_or(true)
        {
            cleaned.push(*point);
        }
    }
    while cleaned.len() > 1
        && cleaned
            .last()
            .map(|last| last.distance(cleaned[0]) <= 1e-6)
            .unwrap_or(false)
    {
        cleaned.pop();
    }
    if cleaned.len() < 3 {
        return Err(import_error("closed outline needs at least 3 points"));
    }
    let start = cleaned[0];
    let mut segments = Vec::new();
    for point in cleaned.iter().skip(1) {
        let id = format!("p{}", *counter);
        *counter += 1;
        segments.push(PathSegment {
            id,
            geometry: SegmentGeometry::Line { to: *point },
        });
    }
    let id = format!("p{}", *counter);
    *counter += 1;
    segments.push(PathSegment {
        id,
        geometry: SegmentGeometry::Line { to: start },
    });
    Ok(BezierPath {
        start,
        segments,
        closed: true,
    })
}

fn find_matching_edges(pieces: &mut [PatternPiece], sewing: &mut Vec<SewingRelation>) {
    struct Edge {
        piece: usize,
        segment_id: String,
        start: Vec2,
        end: Vec2,
        length: f64,
        used: bool,
    }
    let mut edges = Vec::new();
    for (piece_index, piece) in pieces.iter().enumerate() {
        let mut start = piece.outline.start;
        for segment in &piece.outline.segments {
            let end = segment.geometry.to();
            edges.push(Edge {
                piece: piece_index,
                segment_id: segment.id.clone(),
                start,
                end,
                length: start.distance(end),
                used: false,
            });
            start = end;
        }
    }
    let mut matches: Vec<(usize, usize)> = Vec::new();
    for a in 0..edges.len() {
        if edges[a].used || edges[a].length < 5.0 {
            continue;
        }
        for b in (a + 1)..edges.len() {
            if edges[b].used || edges[a].piece == edges[b].piece {
                continue;
            }
            let tolerance = 0.5_f64;
            if (edges[a].length - edges[b].length).abs() <= tolerance {
                edges[a].used = true;
                edges[b].used = true;
                matches.push((a, b));
                break;
            }
        }
    }
    let mut counters = vec![0usize; pieces.len()];
    for (index, (a, b)) in matches.into_iter().enumerate() {
        let piece_a = edges[a].piece;
        let piece_b = edges[b].piece;
        let seg_a = edges[a].segment_id.clone();
        let seg_b = edges[b].segment_id.clone();
        let seam_a = format!("auto_seam_{}_a", counters[piece_a] + 1);
        let seam_b = format!("auto_seam_{}_b", counters[piece_b] + 1);
        counters[piece_a] += 1;
        counters[piece_b] += 1;
        let dir_a = edges[a].end - edges[a].start;
        let dir_b = edges[b].end - edges[b].start;
        let reverse_b = dir_a.dot(dir_b) > 0.0;
        let name_a = format!("Matched edge ({:.1} mm)", edges[a].length);
        let name_b = format!("Matched edge ({:.1} mm)", edges[b].length);
        pieces[piece_a].seam_lines.push(SeamLine {
            id: seam_a.clone(),
            name: name_a,
            segment_ids: vec![seg_a],
        });
        pieces[piece_b].seam_lines.push(SeamLine {
            id: seam_b.clone(),
            name: name_b,
            segment_ids: vec![seg_b],
        });
        sewing.push(SewingRelation {
            id: format!("auto_sew_{}", index + 1),
            name: format!("{} to {}", pieces[piece_a].name, pieces[piece_b].name),
            a: SeamRef {
                piece: pieces[piece_a].id.clone(),
                seam: seam_a,
            },
            b: SeamRef {
                piece: pieces[piece_b].id.clone(),
                seam: seam_b,
            },
            reverse_b,
            ease: None,
            stage: 0,
            start_step: None,
            release_step: None,
        });
    }
}

fn parse_svg(source: &str) -> Result<RawFile> {
    let mut shapes = Vec::new();
    let mut view_scale = 1.0_f64;
    let source_units = "mm".to_owned();
    let mut index = 0usize;
    let mut pending_role_tags: Vec<(String, RawRole)> = Vec::new();
    let bytes = source.as_bytes();
    while index < bytes.len() {
        let Some(rel) = source[index..].find('<') else {
            break;
        };
        let start = index + rel;
        let Some(end_rel) = source[start..].find('>') else {
            break;
        };
        let end = start + end_rel;
        let tag = source[start + 1..end].trim();
        index = end + 1;
        if tag.starts_with('!') || tag.starts_with('?') || tag.starts_with('/') {
            continue;
        }
        let self_closing = tag.ends_with('/');
        let tag = tag.trim_end_matches('/').trim();
        let name_end = tag.find(|c: char| c.is_whitespace()).unwrap_or(tag.len());
        let tag_name = tag[..name_end].to_ascii_lowercase();
        let attrs = parse_attrs(&tag[name_end..]);
        match tag_name.as_str() {
            "svg" => {
                let view_box = attrs.get("viewbox").map(|s| parse_numbers(s));
                let width = attrs.get("width").and_then(|s| parse_length_mm(s));
                if let (Some(width_mm), Some(view_box)) = (width, view_box.as_ref()) {
                    if view_box.len() == 4 && view_box[2].abs() > 1e-9 {
                        view_scale = width_mm / view_box[2].abs();
                    }
                }
            }
            "g" => {
                let class = attr_lower(&attrs, "class");
                let id = attr_lower(&attrs, "id");
                if class.contains("hole") || id.contains("hole") {
                    pending_role_tags.push((
                        id,
                        RawRole::Hole {
                            piece_ref: attrs.get("data-piece").cloned(),
                        },
                    ));
                } else if class.contains("grain") || id.contains("grain") {
                    pending_role_tags.push((
                        id,
                        RawRole::Grain {
                            piece_ref: attrs.get("data-piece").cloned(),
                        },
                    ));
                }
            }
            "path" | "polygon" | "polyline" | "line" | "rect" | "circle" => {
                let role_text = format!(
                    "{} {} {}",
                    attr_lower(&attrs, "data-role"),
                    attr_lower(&attrs, "class"),
                    attr_lower(&attrs, "id")
                );
                let piece_ref = attrs
                    .get("data-piece")
                    .cloned()
                    .filter(|value| !value.trim().is_empty());
                let role_from_tag = pending_role_tags.last().map(|(_, role)| role.clone());
                let mut role = if role_text.contains("hole") {
                    RawRole::Hole {
                        piece_ref: piece_ref.clone(),
                    }
                } else if role_text.contains("grain") {
                    RawRole::Grain {
                        piece_ref: piece_ref.clone(),
                    }
                } else if let Some(tag_role) = role_from_tag {
                    match tag_role {
                        RawRole::Hole {
                            piece_ref: parent_ref,
                        } => RawRole::Hole {
                            piece_ref: piece_ref.clone().or(parent_ref),
                        },
                        RawRole::Grain {
                            piece_ref: parent_ref,
                        } => RawRole::Grain {
                            piece_ref: piece_ref.clone().or(parent_ref),
                        },
                        RawRole::Piece | RawRole::Notch { .. } | RawRole::Allowance { .. } => {
                            RawRole::Piece
                        }
                    }
                } else {
                    RawRole::Piece
                };
                if matches!(role, RawRole::Piece) && tag_name == "line" {
                    role = RawRole::Grain {
                        piece_ref: piece_ref.clone(),
                    };
                }
                let raw_name = attrs
                    .get("data-name")
                    .or_else(|| attrs.get("id"))
                    .cloned()
                    .unwrap_or_default();
                let points = match tag_name.as_str() {
                    "path" => {
                        let d = attrs.get("d").map(String::as_str).unwrap_or("");
                        parse_svg_path(d)?
                    }
                    "polygon" | "polyline" => {
                        let values = attrs
                            .get("points")
                            .map(|s| parse_numbers(s))
                            .unwrap_or_default();
                        values
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|c| Vec2::new(c[0], c[1]))
                            .collect()
                    }
                    "line" => {
                        let x1 = attrs
                            .get("x1")
                            .and_then(|s| s.trim().parse::<f64>().ok())
                            .unwrap_or(0.0);
                        let y1 = attrs
                            .get("y1")
                            .and_then(|s| s.trim().parse::<f64>().ok())
                            .unwrap_or(0.0);
                        let x2 = attrs
                            .get("x2")
                            .and_then(|s| s.trim().parse::<f64>().ok())
                            .unwrap_or(0.0);
                        let y2 = attrs
                            .get("y2")
                            .and_then(|s| s.trim().parse::<f64>().ok())
                            .unwrap_or(0.0);
                        vec![Vec2::new(x1, y1), Vec2::new(x2, y2)]
                    }
                    "rect" => {
                        let x = attrs
                            .get("x")
                            .and_then(|s| s.trim().parse::<f64>().ok())
                            .unwrap_or(0.0);
                        let y = attrs
                            .get("y")
                            .and_then(|s| s.trim().parse::<f64>().ok())
                            .unwrap_or(0.0);
                        let w = attrs
                            .get("width")
                            .and_then(|s| s.trim().parse::<f64>().ok())
                            .unwrap_or(0.0);
                        let h = attrs
                            .get("height")
                            .and_then(|s| s.trim().parse::<f64>().ok())
                            .unwrap_or(0.0);
                        vec![
                            Vec2::new(x, y),
                            Vec2::new(x + w, y),
                            Vec2::new(x + w, y + h),
                            Vec2::new(x, y + h),
                        ]
                    }
                    "circle" => {
                        let cx = attrs
                            .get("cx")
                            .and_then(|s| s.trim().parse::<f64>().ok())
                            .unwrap_or(0.0);
                        let cy = attrs
                            .get("cy")
                            .and_then(|s| s.trim().parse::<f64>().ok())
                            .unwrap_or(0.0);
                        let r = attrs
                            .get("r")
                            .and_then(|s| s.trim().parse::<f64>().ok())
                            .unwrap_or(0.0);
                        (0..24)
                            .map(|i| {
                                let a = std::f64::consts::TAU * i as f64 / 24.0;
                                Vec2::new(cx + r * a.cos(), cy + r * a.sin())
                            })
                            .collect()
                    }
                    _ => Vec::new(),
                };
                let read_f64 = |key: &str, default: f64| -> f64 {
                    attrs
                        .get(key)
                        .and_then(|value| value.trim().parse::<f64>().ok())
                        .unwrap_or(default)
                };
                if attrs.contains_key("data-allowance-mm") || role_text.contains("seam-allowance") {
                    let piece_ref = attrs
                        .get("data-piece-id")
                        .cloned()
                        .or_else(|| attrs.get("data-piece").cloned())
                        .filter(|value| !value.trim().is_empty());
                    let segment = attrs
                        .get("data-segment-id")
                        .cloned()
                        .filter(|value| !value.trim().is_empty());
                    let mm = read_f64("data-allowance-mm", 0.0);
                    let edges = parse_edge_allowances(
                        attrs.get("data-edge-allowances").map(String::as_str),
                    );
                    shapes.push(RawShape {
                        name: raw_name,
                        role: RawRole::Allowance {
                            piece_ref,
                            segment,
                            mm,
                            edges,
                        },
                        points,
                    });
                    continue;
                }
                if attrs.contains_key("data-notch-id") || role_text.contains("notch") {
                    let piece_ref = attrs
                        .get("data-piece-id")
                        .cloned()
                        .or_else(|| attrs.get("data-piece").cloned())
                        .filter(|value| !value.trim().is_empty());
                    let segment = attrs
                        .get("data-segment-id")
                        .cloned()
                        .filter(|value| !value.trim().is_empty());
                    let kind = attrs
                        .get("data-kind")
                        .and_then(|value| value.parse::<NotchKind>().ok())
                        .unwrap_or_default();
                    let label = attrs
                        .get("data-label")
                        .cloned()
                        .filter(|value| !value.trim().is_empty());
                    shapes.push(RawShape {
                        name: raw_name,
                        role: RawRole::Notch {
                            id: attrs
                                .get("data-notch-id")
                                .cloned()
                                .filter(|value| !value.trim().is_empty()),
                            piece_ref,
                            segment,
                            t: read_f64("data-t", 0.5),
                            kind,
                            depth_mm: read_f64("data-depth-mm", 8.0),
                            label,
                        },
                        points,
                    });
                    continue;
                }
                if points.len() >= 2 {
                    shapes.push(RawShape {
                        name: raw_name,
                        role,
                        points,
                    });
                }
                if !self_closing && tag_name == "g" {
                    // handled by pending role stack below (rare); no-op
                }
                if tag_name == "g" && !self_closing {
                    pending_role_tags.clear();
                }
            }
            _ => {}
        }
    }
    if shapes.is_empty() {
        return Err(import_error("SVG contains no pattern outlines"));
    }
    Ok(RawFile {
        source_units,
        mm_per_unit: view_scale,
        shapes,
        approximations: Vec::new(),
        refusals: Vec::new(),
        annotations: Vec::new(),
    })
}

fn parse_attrs(tail: &str) -> std::collections::HashMap<String, String> {
    let mut attrs = std::collections::HashMap::new();
    let chars: Vec<char> = tail.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        while i < chars.len() && (chars[i].is_whitespace() || chars[i] == '/') {
            i += 1;
        }
        let key_start = i;
        while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '=' {
            i += 1;
        }
        if key_start == i {
            i += 1;
            continue;
        }
        let key: String = chars[key_start..i].iter().collect();
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() || chars[i] != '=' {
            continue;
        }
        i += 1;
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let quote = chars[i];
        if quote == '"' || quote == '\'' {
            i += 1;
            let value_start = i;
            while i < chars.len() && chars[i] != quote {
                i += 1;
            }
            let value: String = chars[value_start..i].iter().collect();
            attrs.insert(key.to_ascii_lowercase(), value);
            if i < chars.len() {
                i += 1;
            }
        } else {
            let value_start = i;
            while i < chars.len() && !chars[i].is_whitespace() {
                i += 1;
            }
            let value: String = chars[value_start..i].iter().collect();
            attrs.insert(key.to_ascii_lowercase(), value);
        }
    }
    attrs
}

fn attr_lower(attrs: &std::collections::HashMap<String, String>, key: &str) -> String {
    attrs
        .get(key)
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default()
}

fn parse_numbers(text: &str) -> Vec<f64> {
    let cleaned = text.replace([',', ';'], " ");
    cleaned
        .split_whitespace()
        .filter_map(|token| {
            token
                .trim_matches(|c: char| c.is_ascii_alphabetic())
                .parse::<f64>()
                .ok()
        })
        .collect()
}

fn parse_length_mm(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    let number_end = trimmed
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
        .unwrap_or(trimmed.len());
    let number: f64 = trimmed[..number_end].parse().ok()?;
    let unit = trimmed[number_end..].trim().to_ascii_lowercase();
    match unit.as_str() {
        "" | "mm" => Some(number),
        "cm" => Some(number * 10.0),
        "in" => Some(number * 25.4),
        "m" => Some(number * 1000.0),
        "px" | "pt" => Some(number * 25.4 / 96.0),
        _ => Some(number),
    }
}

fn parse_svg_path(d: &str) -> Result<Vec<Vec2>> {
    let mut points: Vec<Vec2> = Vec::new();
    let mut tokens = Vec::new();
    let mut current = String::new();
    for c in d.chars() {
        if c.is_ascii_alphabetic() {
            if !current.trim().is_empty() {
                tokens.push(current.trim().to_owned());
            }
            current.clear();
            tokens.push(c.to_string());
        } else if c == ',' || c.is_whitespace() {
            if !current.trim().is_empty() {
                tokens.push(current.trim().to_owned());
                current.clear();
            }
        } else if c == '-' && !current.is_empty() && !current.ends_with(['e', 'E']) {
            tokens.push(current.trim().to_owned());
            current.clear();
            current.push(c);
        } else {
            current.push(c);
        }
    }
    if !current.trim().is_empty() {
        tokens.push(current.trim().to_owned());
    }
    let mut i = 0usize;
    let mut command = 'M';
    let mut current_point = Vec2::zero();
    let mut start_point = Vec2::zero();
    let mut last_control: Option<Vec2> = None;
    let read = |i: &mut usize| -> Result<f64> {
        let token = tokens
            .get(*i)
            .ok_or_else(|| import_error("SVG path ended before its coordinates"))?;
        *i += 1;
        token
            .parse::<f64>()
            .map_err(|_| import_error(format!("invalid SVG path number '{token}'")))
    };
    while i < tokens.len() {
        if tokens[i].len() == 1 && tokens[i].chars().next().unwrap().is_ascii_alphabetic() {
            command = tokens[i].chars().next().unwrap();
            i += 1;
            if command == 'Z' || command == 'z' {
                if points
                    .first()
                    .map(|p| p.distance(current_point) > 1e-6)
                    .unwrap_or(false)
                {
                    points.push(start_point);
                }
                current_point = start_point;
                last_control = None;
                continue;
            }
        }
        match command {
            'M' | 'm' => {
                let x = read(&mut i)?;
                let y = read(&mut i)?;
                let next = if command == 'm' {
                    current_point + Vec2::new(x, y)
                } else {
                    Vec2::new(x, y)
                };
                points.push(next);
                current_point = next;
                start_point = next;
                command = if command == 'm' { 'l' } else { 'L' };
                last_control = None;
            }
            'L' | 'l' => {
                let x = read(&mut i)?;
                let y = read(&mut i)?;
                let next = if command == 'l' {
                    current_point + Vec2::new(x, y)
                } else {
                    Vec2::new(x, y)
                };
                points.push(next);
                current_point = next;
                last_control = None;
            }
            'H' | 'h' => {
                let x = read(&mut i)?;
                let next = Vec2::new(
                    if command == 'h' {
                        current_point.x + x
                    } else {
                        x
                    },
                    current_point.y,
                );
                points.push(next);
                current_point = next;
                last_control = None;
            }
            'V' | 'v' => {
                let y = read(&mut i)?;
                let next = Vec2::new(
                    current_point.x,
                    if command == 'v' {
                        current_point.y + y
                    } else {
                        y
                    },
                );
                points.push(next);
                current_point = next;
                last_control = None;
            }
            'C' | 'c' => {
                let x1 = read(&mut i)?;
                let y1 = read(&mut i)?;
                let x2 = read(&mut i)?;
                let y2 = read(&mut i)?;
                let x = read(&mut i)?;
                let y = read(&mut i)?;
                let base = if command == 'c' {
                    current_point
                } else {
                    Vec2::zero()
                };
                let c1 = base + Vec2::new(x1, y1);
                let c2 = base + Vec2::new(x2, y2);
                let end = base + Vec2::new(x, y);
                for step in 1..=10 {
                    let t = step as f64 / 10.0;
                    let u = 1.0 - t;
                    let p = current_point * (u * u * u)
                        + c1 * (3.0 * u * u * t)
                        + c2 * (3.0 * u * t * t)
                        + end * (t * t * t);
                    points.push(p);
                }
                current_point = end;
                last_control = Some(c2);
            }
            'S' | 's' => {
                let x2 = read(&mut i)?;
                let y2 = read(&mut i)?;
                let x = read(&mut i)?;
                let y = read(&mut i)?;
                let base = if command == 's' {
                    current_point
                } else {
                    Vec2::zero()
                };
                let c1 = last_control
                    .map(|c| current_point * 2.0 - c)
                    .unwrap_or(current_point);
                let c2 = base + Vec2::new(x2, y2);
                let end = base + Vec2::new(x, y);
                for step in 1..=10 {
                    let t = step as f64 / 10.0;
                    let u = 1.0 - t;
                    let p = current_point * (u * u * u)
                        + c1 * (3.0 * u * u * t)
                        + c2 * (3.0 * u * t * t)
                        + end * (t * t * t);
                    points.push(p);
                }
                current_point = end;
                last_control = Some(c2);
            }
            other => {
                return Err(import_error(format!(
                    "unsupported SVG path command '{other}'"
                )));
            }
        }
    }
    Ok(points)
}

/// Ordered `(x, y)` pairs of a repeated point code (for example 10/20 vertices of a LEADER).
fn collect_point_pairs(entity: &DxfEntity, x_code: i32, y_code: i32) -> Vec<Vec2> {
    let mut points = Vec::new();
    let mut pending_x: Option<f64> = None;
    for (code, value) in &entity.tags {
        if *code == x_code {
            pending_x = value.trim().parse::<f64>().ok();
        } else if *code == y_code {
            if let (Some(x), Ok(y)) = (pending_x.take(), value.trim().parse::<f64>()) {
                points.push(Vec2::new(x, y));
            }
        }
    }
    points
}

fn parse_dxf(source: &str) -> Result<RawFile> {
    const SPLINE_TOLERANCE_MM: f64 = 0.25;
    const ARC_TOLERANCE_MM: f64 = 0.1;
    let lines: Vec<&str> = source.lines().collect();
    let mut pairs: Vec<(i32, String)> = Vec::new();
    let mut li = 0usize;
    while li + 1 < lines.len() {
        if let Ok(code) = lines[li].trim().parse::<i32>() {
            pairs.push((code, lines[li + 1].trim().to_owned()));
            li += 2;
        } else {
            li += 1;
        }
    }
    let mut source_units = "mm".to_owned();
    let mut mm_per_unit = 1.0_f64;
    let mut entities: Vec<DxfEntity> = Vec::new();
    let mut blocks: Vec<DxfBlock> = Vec::new();
    let mut section = String::new();
    let mut index = 0usize;
    while index < pairs.len() {
        let (code, value) = &pairs[index];
        if *code == 0 && value.eq_ignore_ascii_case("SECTION") {
            if let Some((2, name)) = pairs.get(index + 1) {
                section = name.to_ascii_uppercase();
                index += 2;
                if section == "ENTITIES" || section == "BLOCKS" {
                    let start = index;
                    while index < pairs.len() {
                        if pairs[index].0 == 0 && pairs[index].1.eq_ignore_ascii_case("ENDSEC") {
                            break;
                        }
                        index += 1;
                    }
                    let slice = &pairs[start..index];
                    let list = dxf_split_entities(slice);
                    if section == "ENTITIES" {
                        entities.extend(list);
                    } else {
                        let mut j = 0usize;
                        while j < list.len() {
                            if list[j].kind == "BLOCK" {
                                let name = list[j].first(2).unwrap_or("").to_ascii_uppercase();
                                let base = Vec2::new(
                                    list[j].f64(10).unwrap_or(0.0),
                                    list[j].f64(20).unwrap_or(0.0),
                                );
                                j += 1;
                                let body_start = j;
                                while j < list.len() && list[j].kind != "ENDBLK" {
                                    j += 1;
                                }
                                blocks.push(DxfBlock {
                                    name,
                                    base,
                                    entities: list[body_start..j].to_vec(),
                                });
                            }
                            j += 1;
                        }
                    }
                    continue;
                }
                continue;
            }
        }
        if *code == 9 && value == "$INSUNITS" {
            if let Some((70, value)) = pairs.get(index + 1) {
                if let Ok(units) = value.parse::<i32>() {
                    match units {
                        1 => {
                            source_units = "in".to_owned();
                            mm_per_unit = 25.4;
                        }
                        4 => {
                            source_units = "mm".to_owned();
                            mm_per_unit = 1.0;
                        }
                        5 => {
                            source_units = "cm".to_owned();
                            mm_per_unit = 10.0;
                        }
                        6 => {
                            source_units = "m".to_owned();
                            mm_per_unit = 1000.0;
                        }
                        _ => {}
                    }
                }
            }
        }
        if *code == 0 && value.eq_ignore_ascii_case("ENDSEC") {
            section.clear();
        }
        index += 1;
    }
    // LEADER entities carry no text of their own: group 340 is a hard-pointer handle to the
    // TEXT/MTEXT entity that holds the label. Resolve those handles once so the TEXT is imported
    // at the leader's end instead of being imported twice.
    let mut leader_text_handles: BTreeSet<String> = BTreeSet::new();
    let mut leader_texts: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    for entity in &entities {
        if entity.kind != "LEADER" {
            continue;
        }
        let handle = entity.first(340).unwrap_or("").trim().to_ascii_uppercase();
        if handle.is_empty() {
            continue;
        }
        if let Some(target) = entities.iter().find(|candidate| {
            matches!(candidate.kind.as_str(), "TEXT" | "MTEXT")
                && candidate
                    .first(5)
                    .unwrap_or("")
                    .trim()
                    .eq_ignore_ascii_case(&handle)
        }) {
            let text = target
                .tags
                .iter()
                .filter(|(code, _)| *code == 1 || *code == 3)
                .map(|(_, value)| value.as_str())
                .collect::<String>();
            if !text.trim().is_empty() {
                leader_text_handles.insert(handle.clone());
                leader_texts.insert(handle, text);
            }
        }
    }
    let mut shapes: Vec<RawShape> = Vec::new();
    let mut approximations: Vec<String> = Vec::new();
    let mut refusals: Vec<String> = Vec::new();
    let mut annotations: Vec<PatternAnnotation> = Vec::new();
    let mut context = DxfContext {
        blocks: &blocks,
        approximations: &mut approximations,
        refusals: &mut refusals,
        annotations: &mut annotations,
        mm_per_unit,
        leader_text_handles: &leader_text_handles,
        leader_texts: &leader_texts,
        arc_tolerance_mm: ARC_TOLERANCE_MM,
        spline_tolerance_mm: SPLINE_TOLERANCE_MM,
    };
    context.expand(&entities, DxfXform::identity(), None, 0, &mut shapes);
    if shapes.is_empty() {
        return Err(import_error("DXF contains no pattern outlines"));
    }
    Ok(RawFile {
        source_units,
        mm_per_unit,
        shapes,
        approximations,
        refusals,
        annotations,
    })
}

#[derive(Clone, Debug)]
struct DxfEntity {
    kind: String,
    tags: Vec<(i32, String)>,
}

impl DxfEntity {
    fn first(&self, code: i32) -> Option<&str> {
        self.tags
            .iter()
            .find(|(c, _)| *c == code)
            .map(|(_, v)| v.as_str())
    }
    fn f64(&self, code: i32) -> Option<f64> {
        self.first(code).and_then(|v| v.trim().parse::<f64>().ok())
    }
    fn int(&self, code: i32, default: i32) -> i32 {
        self.first(code)
            .and_then(|v| v.trim().parse::<i32>().ok())
            .unwrap_or(default)
    }
    fn layer(&self) -> String {
        self.first(8).unwrap_or("").to_owned()
    }
    fn meta(&self) -> Option<String> {
        self.first(1000).map(str::to_owned)
    }
}

fn dxf_split_entities(pairs: &[(i32, String)]) -> Vec<DxfEntity> {
    let mut out = Vec::new();
    let mut current: Option<DxfEntity> = None;
    for (code, value) in pairs {
        if *code == 0 {
            if let Some(entity) = current.take() {
                out.push(entity);
            }
            current = Some(DxfEntity {
                kind: value.to_ascii_uppercase(),
                tags: Vec::new(),
            });
        } else if let Some(entity) = current.as_mut() {
            entity.tags.push((*code, value.clone()));
        }
    }
    if let Some(entity) = current {
        out.push(entity);
    }
    out
}

#[derive(Clone, Debug)]
struct DxfBlock {
    name: String,
    base: Vec2,
    entities: Vec<DxfEntity>,
}

#[derive(Clone, Copy, Debug)]
struct DxfXform {
    m11: f64,
    m12: f64,
    m21: f64,
    m22: f64,
    tx: f64,
    ty: f64,
}

impl DxfXform {
    fn identity() -> Self {
        Self {
            m11: 1.0,
            m12: 0.0,
            m21: 0.0,
            m22: 1.0,
            tx: 0.0,
            ty: 0.0,
        }
    }
    fn apply(&self, p: Vec2) -> Vec2 {
        Vec2::new(
            self.m11 * p.x + self.m12 * p.y + self.tx,
            self.m21 * p.x + self.m22 * p.y + self.ty,
        )
    }
    fn compose(parent: &Self, child: &Self) -> Self {
        let t = parent.apply(Vec2::new(child.tx, child.ty));
        Self {
            m11: parent.m11 * child.m11 + parent.m12 * child.m21,
            m12: parent.m11 * child.m12 + parent.m12 * child.m22,
            m21: parent.m21 * child.m11 + parent.m22 * child.m21,
            m22: parent.m21 * child.m12 + parent.m22 * child.m22,
            tx: t.x,
            ty: t.y,
        }
    }
    fn insert(base: Vec2, position: Vec2, sx: f64, sy: f64, rotation_rad: f64) -> Self {
        let c = rotation_rad.cos();
        let s = rotation_rad.sin();
        let m11 = c * sx;
        let m12 = -s * sy;
        let m21 = s * sx;
        let m22 = c * sy;
        let bx = -(m11 * base.x + m12 * base.y) + position.x;
        let by = -(m21 * base.x + m22 * base.y) + position.y;
        Self {
            m11,
            m12,
            m21,
            m22,
            tx: bx,
            ty: by,
        }
    }
}

struct DxfContext<'a> {
    blocks: &'a [DxfBlock],
    approximations: &'a mut Vec<String>,
    refusals: &'a mut Vec<String>,
    annotations: &'a mut Vec<PatternAnnotation>,
    mm_per_unit: f64,
    leader_text_handles: &'a BTreeSet<String>,
    leader_texts: &'a std::collections::BTreeMap<String, String>,
    arc_tolerance_mm: f64,
    spline_tolerance_mm: f64,
}

impl DxfContext<'_> {
    fn expand(
        &mut self,
        entities: &[DxfEntity],
        xform: DxfXform,
        layer_override: Option<&str>,
        depth: usize,
        shapes: &mut Vec<RawShape>,
    ) {
        let mut i = 0usize;
        while i < entities.len() {
            let entity = &entities[i];
            let layer = {
                let own = entity.layer();
                if own.is_empty() || own == "0" {
                    layer_override.unwrap_or(&own).to_owned()
                } else {
                    own
                }
            };
            match entity.kind.as_str() {
                "POLYLINE" => {
                    let closed = entity.int(70, 0) & 1 != 0;
                    let meta = entity.meta();
                    let mut vertices: Vec<(Vec2, f64)> = Vec::new();
                    i += 1;
                    while i < entities.len() && entities[i].kind == "VERTEX" {
                        let x = entities[i].f64(10).unwrap_or(0.0);
                        let y = entities[i].f64(20).unwrap_or(0.0);
                        let bulge = entities[i].f64(42).unwrap_or(0.0);
                        vertices.push((Vec2::new(x, y), bulge));
                        i += 1;
                    }
                    while i < entities.len() && entities[i].kind != "SEQEND" {
                        i += 1;
                    }
                    self.add_polyline(&layer, &vertices, closed, meta.as_deref(), &xform, shapes);
                }
                "LWPOLYLINE" => {
                    let closed = entity.int(70, 0) & 1 != 0;
                    let mut vertices: Vec<(Vec2, f64)> = Vec::new();
                    let mut x: Option<f64> = None;
                    let mut y: Option<f64> = None;
                    let mut bulge = 0.0;
                    for (code, value) in &entity.tags {
                        match *code {
                            10 => {
                                if let (Some(px), Some(py)) = (x, y) {
                                    vertices.push((Vec2::new(px, py), bulge));
                                }
                                x = value.parse::<f64>().ok();
                                y = None;
                                bulge = 0.0;
                            }
                            20 => y = value.parse::<f64>().ok(),
                            42 => bulge = value.parse::<f64>().unwrap_or(0.0),
                            _ => {}
                        }
                    }
                    if let (Some(px), Some(py)) = (x, y) {
                        vertices.push((Vec2::new(px, py), bulge));
                    }
                    self.add_polyline(
                        &layer,
                        &vertices,
                        closed,
                        entity.meta().as_deref(),
                        &xform,
                        shapes,
                    );
                }
                "LINE" => {
                    let a = Vec2::new(entity.f64(10).unwrap_or(0.0), entity.f64(20).unwrap_or(0.0));
                    let b = Vec2::new(entity.f64(11).unwrap_or(0.0), entity.f64(21).unwrap_or(0.0));
                    push_dxf_shape(
                        shapes,
                        &layer,
                        vec![xform.apply(a), xform.apply(b)],
                        false,
                        entity.meta().as_deref(),
                    );
                }
                "CIRCLE" => {
                    let center =
                        Vec2::new(entity.f64(10).unwrap_or(0.0), entity.f64(20).unwrap_or(0.0));
                    let radius = entity.f64(40).unwrap_or(0.0).abs();
                    if radius > 0.0 {
                        let points: Vec<Vec2> = (0..24)
                            .map(|step| {
                                let a = std::f64::consts::TAU * step as f64 / 24.0;
                                xform.apply(center + Vec2::new(radius * a.cos(), radius * a.sin()))
                            })
                            .collect();
                        push_dxf_shape(shapes, &layer, points, true, entity.meta().as_deref());
                        self.approximations.push(format!(
                            "DXF CIRCLE on layer {layer} approximated by 24 segments"
                        ));
                    }
                }
                "SPLINE" => {
                    if let Some(points) = self.spline_points(entity, &xform, &layer) {
                        push_dxf_shape(shapes, &layer, points, false, entity.meta().as_deref());
                    }
                }
                "INSERT" | "MINSERT" => {
                    let kind = entity.kind.clone();
                    let mut next = i + 1;
                    let attr_start = next;
                    while next < entities.len() && entities[next].kind == "ATTRIB" {
                        next += 1;
                    }
                    let attrs = &entities[attr_start..next];
                    let has_seqend = next < entities.len() && entities[next].kind == "SEQEND";
                    if has_seqend {
                        i = next;
                    } else {
                        i = next.saturating_sub(1);
                    }
                    let block_name = entity.first(2).unwrap_or("").to_ascii_uppercase();
                    if block_name.starts_with("*D") {
                        self.refusals.push(format!(
                            "DXF {kind} block '{block_name}' on layer {layer} refused: anonymous dimension picture block; the DIMENSION entity supplies the text and this picture geometry is not imported"
                        ));
                        // Skip the INSERT and its trailing ATTRIB/SEQEND records; `continue`
                        // skips the loop's own increment, so land on the next entity here.
                        i = if has_seqend { next + 1 } else { next };
                        continue;
                    }
                    let cols = entity.int(70, 1).max(1);
                    let rows = entity.int(71, 1).max(1);
                    let total = (cols as usize).saturating_mul(rows as usize);
                    let is_array = cols > 1 || rows > 1;
                    if total > 64 {
                        self.refusals.push(format!(
                            "DXF {kind} array on layer {layer} refused: array {cols}x{rows} = {total} instances exceeds the limit of 64"
                        ));
                        i += 1;
                        continue;
                    }
                    let Some(block) = self.blocks.iter().find(|b| b.name == block_name) else {
                        if is_array {
                            self.refusals.push(format!(
                                "DXF {kind} block '{block_name}' on layer {layer} refused: block '{block_name}' is not defined; array insert {cols}x{rows} is not expanded"
                            ));
                        } else {
                            self.refusals.push(format!(
                                "DXF {kind} on layer {layer} refused: block '{block_name}' is not defined"
                            ));
                        }
                        i += 1;
                        continue;
                    };
                    if depth >= 8 {
                        self.refusals.push(format!(
                            "DXF {kind} block '{block_name}' on layer {layer} refused: nesting deeper than 8"
                        ));
                        i += 1;
                        continue;
                    }
                    let position =
                        Vec2::new(entity.f64(10).unwrap_or(0.0), entity.f64(20).unwrap_or(0.0));
                    let sx = entity.f64(41).unwrap_or(1.0);
                    let sy = entity.f64(42).unwrap_or(1.0);
                    let rotation_rad = entity.f64(50).unwrap_or(0.0).to_radians();
                    let col_spacing = entity.f64(44).unwrap_or(0.0);
                    let row_spacing = entity.f64(45).unwrap_or(0.0);
                    if is_array {
                        self.approximations.push(format!(
                            "DXF {kind} array on layer {layer}: array {cols}x{rows} = {total} instances expanded (column spacing {:.2} mm, row spacing {:.2} mm)",
                            col_spacing, row_spacing
                        ));
                    }
                    let axis_x = Vec2::new(rotation_rad.cos(), rotation_rad.sin());
                    let axis_y = Vec2::new(-rotation_rad.sin(), rotation_rad.cos());
                    for row in 0..rows {
                        for col in 0..cols {
                            let offset = axis_x * (col as f64 * col_spacing)
                                + axis_y * (row as f64 * row_spacing);
                            let instance_pos = position + offset;
                            let local =
                                DxfXform::insert(block.base, instance_pos, sx, sy, rotation_rad);
                            let child = DxfXform::compose(&xform, &local);
                            self.expand(&block.entities, child, Some(&layer), depth + 1, shapes);
                        }
                    }
                    for attrib in attrs {
                        let attrib_layer = {
                            let own = attrib.layer();
                            if own.is_empty() || own == "0" {
                                layer.clone()
                            } else {
                                own
                            }
                        };
                        let tag = attrib.first(2).unwrap_or("").trim().to_owned();
                        let text = attrib.first(1).unwrap_or("").trim().to_owned();
                        let flags = attrib.int(70, 0);
                        if flags & 1 != 0 {
                            self.refusals.push(format!(
                                "DXF ATTRIB tag '{tag}' on layer {attrib_layer} refused: invisible attribute (flag 1)"
                            ));
                            continue;
                        }
                        if tag.is_empty() {
                            self.refusals.push(format!(
                                "DXF ATTRIB on layer {attrib_layer} refused: no tag (group 2)"
                            ));
                            continue;
                        }
                        if text.is_empty() {
                            self.refusals.push(format!(
                                "DXF ATTRIB tag '{tag}' on layer {attrib_layer} refused: empty attribute text"
                            ));
                            continue;
                        }
                        let pos = xform.apply(Vec2::new(
                            attrib.f64(10).unwrap_or(0.0),
                            attrib.f64(20).unwrap_or(0.0),
                        ));
                        let index = self.annotations.len() + 1;
                        self.annotations.push(PatternAnnotation {
                            id: format!("annotation-{index}"),
                            name: tag,
                            text,
                            position_mm: pos,
                            layer: attrib_layer,
                        });
                    }
                }
                "ARRAY" => {
                    // Legacy (R13/R14) ARRAY entity. Modern associative arrays are anonymous block
                    // INSERTs (block name starting with `*`), which the INSERT arm already expands.
                    // An ARRAY is read as a rectangular grid with the INSERT array codes: block
                    // name (2), insertion point (10/20), scale (41/42), rotation (50), column and
                    // row counts (70/71) and column and row spacing (44/45). Some old writers put
                    // the spacing in 40/41 (the R12 REPEAT/ENDREP codes); those are accepted when
                    // 44/45 are absent, and then the scale stays 1.
                    let block_name = entity.first(2).unwrap_or("").trim().to_ascii_uppercase();
                    if block_name.is_empty() {
                        self.refusals.push(format!(
                            "DXF ARRAY on layer {layer} refused: no block name (group 2); array geometry cannot be resolved"
                        ));
                        i += 1;
                        continue;
                    }
                    let has_counts = entity
                        .tags
                        .iter()
                        .any(|(code, _)| *code == 70 || *code == 71);
                    if !has_counts {
                        self.refusals.push(format!(
                            "DXF ARRAY block '{block_name}' on layer {layer} refused: no column/row counts (group codes 70/71); a polar or associative-only ARRAY carries no rectangular grid to expand"
                        ));
                        i += 1;
                        continue;
                    }
                    let cols = entity.int(70, 1).max(1);
                    let rows = entity.int(71, 1).max(1);
                    let total = (cols as usize).saturating_mul(rows as usize);
                    if total > 64 {
                        self.refusals.push(format!(
                            "DXF ARRAY block '{block_name}' on layer {layer} refused: array {cols}x{rows} = {total} instances exceeds the limit of 64"
                        ));
                        i += 1;
                        continue;
                    }
                    let has_insert_spacing = entity
                        .tags
                        .iter()
                        .any(|(code, _)| *code == 44 || *code == 45);
                    let col_spacing = if has_insert_spacing {
                        entity.f64(44).unwrap_or(0.0)
                    } else {
                        entity.f64(40).unwrap_or(0.0)
                    };
                    let row_spacing = if has_insert_spacing {
                        entity.f64(45).unwrap_or(0.0)
                    } else {
                        entity.f64(41).unwrap_or(0.0)
                    };
                    if (cols > 1 && col_spacing.abs() <= 1e-9)
                        || (rows > 1 && row_spacing.abs() <= 1e-9)
                    {
                        self.refusals.push(format!(
                            "DXF ARRAY block '{block_name}' on layer {layer} refused: array {cols}x{rows} has zero spacing (column {:.2} mm, row {:.2} mm); instances would overlap",
                            col_spacing, row_spacing
                        ));
                        i += 1;
                        continue;
                    }
                    let Some(block) = self.blocks.iter().find(|b| b.name == block_name) else {
                        self.refusals.push(format!(
                            "DXF ARRAY block '{block_name}' on layer {layer} refused: block '{block_name}' is not defined; array {cols}x{rows} is not expanded"
                        ));
                        i += 1;
                        continue;
                    };
                    if depth >= 8 {
                        self.refusals.push(format!(
                            "DXF ARRAY block '{block_name}' on layer {layer} refused: nesting deeper than 8"
                        ));
                        i += 1;
                        continue;
                    }
                    let position =
                        Vec2::new(entity.f64(10).unwrap_or(0.0), entity.f64(20).unwrap_or(0.0));
                    let (sx, sy) = if has_insert_spacing {
                        (entity.f64(41).unwrap_or(1.0), entity.f64(42).unwrap_or(1.0))
                    } else {
                        (1.0, 1.0)
                    };
                    let rotation_rad = entity.f64(50).unwrap_or(0.0).to_radians();
                    self.approximations.push(format!(
                        "DXF ARRAY block '{block_name}' on layer {layer}: array {cols}x{rows} = {total} instances expanded (column spacing {:.2} mm, row spacing {:.2} mm)",
                        col_spacing, row_spacing
                    ));
                    let axis_x = Vec2::new(rotation_rad.cos(), rotation_rad.sin());
                    let axis_y = Vec2::new(-rotation_rad.sin(), rotation_rad.cos());
                    for row in 0..rows {
                        for col in 0..cols {
                            let offset = axis_x * (col as f64 * col_spacing)
                                + axis_y * (row as f64 * row_spacing);
                            let instance_pos = position + offset;
                            let local =
                                DxfXform::insert(block.base, instance_pos, sx, sy, rotation_rad);
                            let child = DxfXform::compose(&xform, &local);
                            self.expand(&block.entities, child, Some(&layer), depth + 1, shapes);
                        }
                    }
                }
                "ATTRIB" => {
                    let tag = entity.first(2).unwrap_or("").trim().to_owned();
                    self.refusals.push(format!(
                        "DXF ATTRIB tag '{tag}' on layer {layer} refused: not attached to an INSERT"
                    ));
                }
                "TEXT" | "MTEXT" => {
                    let text_handle = entity.first(5).unwrap_or("").trim().to_ascii_uppercase();
                    if !text_handle.is_empty() && self.leader_text_handles.contains(&text_handle) {
                        // Imported once by its LEADER (group 340 reference) at the leader end.
                        i += 1;
                        continue;
                    }
                    let text = entity
                        .tags
                        .iter()
                        .filter(|(code, _)| *code == 1 || *code == 3)
                        .map(|(_, v)| v.as_str())
                        .collect::<String>();
                    let position =
                        Vec2::new(entity.f64(10).unwrap_or(0.0), entity.f64(20).unwrap_or(0.0));
                    let position = xform.apply(position);
                    let layer_name = layer.clone();
                    let name = layer_name
                        .strip_prefix("MUSLIN_ANNOTATION_")
                        .or_else(|| layer_name.strip_prefix("muslin_annotation_"))
                        .unwrap_or(&layer_name)
                        .to_owned();
                    let index = self.annotations.len() + 1;
                    if text.trim().is_empty() {
                        self.refusals.push(format!(
                            "DXF {} on layer {layer} refused: empty text",
                            entity.kind
                        ));
                    } else {
                        self.annotations.push(PatternAnnotation {
                            id: format!("annotation-{index}"),
                            name: if name.is_empty() {
                                format!("Text {index}")
                            } else {
                                name
                            },
                            text,
                            position_mm: position,
                            layer: layer_name,
                        });
                    }
                }
                "DIMENSION" => {
                    // Dimension geometry lives in an anonymous picture block (`*D#`) that this
                    // importer does not read; the label is the override text (group 1) or the
                    // measured value (group 42, or the distance between definition points
                    // 13/14 for linear and aligned dimensions), converted to millimetres.
                    let dim_type = entity.int(70, 0) & 0x07;
                    let type_label = match dim_type {
                        0 => "rotated",
                        1 => "aligned",
                        2 => "angular",
                        3 => "diameter",
                        4 => "radius",
                        5 => "angular_3pt",
                        6 => "ordinate",
                        _ => "unknown",
                    };
                    let override_text = entity.first(1).unwrap_or("").trim().to_owned();
                    let text = if override_text == " " {
                        self.refusals.push(format!(
                            "DXF DIMENSION ({type_label}) on layer {layer} refused: text suppressed (override is a single space)"
                        ));
                        i += 1;
                        continue;
                    } else if !override_text.is_empty() && override_text != "<>" {
                        override_text
                    } else {
                        let measured = entity
                            .f64(42)
                            .filter(|value| value.is_finite() && *value > 0.0)
                            .or_else(|| {
                                match (
                                    entity.f64(13),
                                    entity.f64(23),
                                    entity.f64(14),
                                    entity.f64(24),
                                ) {
                                    (Some(x13), Some(y13), Some(x14), Some(y14)) => {
                                        let distance = Vec2::new(x14 - x13, y14 - y13).length();
                                        (distance > 0.0).then_some(distance)
                                    }
                                    _ => None,
                                }
                            });
                        let Some(measured) = measured else {
                            self.refusals.push(format!(
                                "DXF DIMENSION ({type_label}) on layer {layer} refused: no text override (group 1) and no measurement (group 42 or definition points 13/14); the picture block is not read"
                            ));
                            i += 1;
                            continue;
                        };
                        format!("{:.1} mm", measured * self.mm_per_unit)
                    };
                    let position = if entity.first(11).is_some() && entity.first(21).is_some() {
                        Vec2::new(entity.f64(11).unwrap_or(0.0), entity.f64(21).unwrap_or(0.0))
                    } else {
                        Vec2::new(entity.f64(10).unwrap_or(0.0), entity.f64(20).unwrap_or(0.0))
                    };
                    let position = xform.apply(position);
                    let index = self.annotations.len() + 1;
                    self.annotations.push(PatternAnnotation {
                        id: format!("annotation-{index}"),
                        name: format!("DIMENSION_{type_label}_{index}"),
                        text,
                        position_mm: position,
                        layer,
                    });
                }
                "LEADER" => {
                    let points = collect_point_pairs(entity, 10, 20);
                    if points.is_empty() {
                        self.refusals.push(format!(
                            "DXF LEADER on layer {layer} refused: no vertices (group 10/20)"
                        ));
                        i += 1;
                        continue;
                    }
                    let handle_ref = entity.first(340).unwrap_or("").trim().to_ascii_uppercase();
                    if handle_ref.is_empty() {
                        self.refusals.push(format!(
                            "DXF LEADER on layer {layer} refused: no annotation reference (group 340); a leader with no text reference is not imported"
                        ));
                        i += 1;
                        continue;
                    }
                    let Some(text) = self.leader_texts.get(&handle_ref) else {
                        self.refusals.push(format!(
                            "DXF LEADER on layer {layer} refused: annotation reference handle '{handle_ref}' (group 340) does not resolve to a TEXT/MTEXT entity in this file"
                        ));
                        i += 1;
                        continue;
                    };
                    if entity.int(72, 0) == 1 {
                        self.approximations.push(format!(
                            "DXF LEADER on layer {layer}: spline path type (group 72 = 1) read from its {} listed vertices (group 10/20), not resampled",
                            points.len()
                        ));
                    }
                    let index = self.annotations.len() + 1;
                    let position = xform.apply(*points.last().unwrap());
                    self.annotations.push(PatternAnnotation {
                        id: format!("annotation-{index}"),
                        name: format!("LEADER_{index}"),
                        text: text.clone(),
                        position_mm: position,
                        layer,
                    });
                }
                "MLEADER" => {
                    // MLEADER wraps its data in `300 CONTEXT_DATA{` ... `301 }` sections;
                    // `302 LEADER{` ... `303 }` hold leader lines, `304 LEADER_LINE{` ... `305 }`
                    // hold each line's vertices, and 304 outside a leader line is one line of
                    // text content. 10/20 are leader vertices inside a leader line and the
                    // content base position outside one; 12/22 are the text location.
                    let mut in_leader_line = false;
                    let mut leader_points: Vec<Vec2> = Vec::new();
                    let mut content_points: Vec<Vec2> = Vec::new();
                    let mut text_points: Vec<Vec2> = Vec::new();
                    let mut texts: Vec<String> = Vec::new();
                    let mut content_type: Option<i32> = None;
                    let mut pending_x: Option<f64> = None;
                    for (code, value) in &entity.tags {
                        match *code {
                            304 => {
                                if value.trim() == "LEADER_LINE{" {
                                    in_leader_line = true;
                                } else if !in_leader_line {
                                    texts.push(value.clone());
                                }
                            }
                            305 => in_leader_line = false,
                            10 => pending_x = value.trim().parse::<f64>().ok(),
                            20 => {
                                if let (Some(x), Ok(y)) =
                                    (pending_x.take(), value.trim().parse::<f64>())
                                {
                                    if in_leader_line {
                                        leader_points.push(Vec2::new(x, y));
                                    } else {
                                        content_points.push(Vec2::new(x, y));
                                    }
                                }
                            }
                            12 => pending_x = value.trim().parse::<f64>().ok(),
                            22 => {
                                if let (Some(x), Ok(y)) =
                                    (pending_x.take(), value.trim().parse::<f64>())
                                {
                                    text_points.push(Vec2::new(x, y));
                                }
                            }
                            172 => content_type = value.trim().parse::<i32>().ok(),
                            _ => {}
                        }
                    }
                    let text_joined = texts
                        .iter()
                        .map(|line| line.trim())
                        .filter(|line| !line.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n");
                    if text_joined.is_empty() {
                        let reason = match content_type {
                            Some(1) | Some(3) => {
                                format!(
                                    "content is a block (group 172 = {}); block content is not read and no text content (group 304) is present",
                                    content_type.unwrap_or(0)
                                )
                            }
                            _ => "no text content (group 304)".to_owned(),
                        };
                        self.refusals
                            .push(format!("DXF MLEADER on layer {layer} refused: {reason}"));
                        i += 1;
                        continue;
                    }
                    let Some(position) = text_points
                        .first()
                        .or_else(|| content_points.first())
                        .or_else(|| leader_points.last())
                        .copied()
                    else {
                        self.refusals.push(format!(
                            "DXF MLEADER on layer {layer} refused: no text location (group 12/22), content base position or leader vertex (group 10/20)"
                        ));
                        i += 1;
                        continue;
                    };
                    let position = xform.apply(position);
                    let index = self.annotations.len() + 1;
                    self.annotations.push(PatternAnnotation {
                        id: format!("annotation-{index}"),
                        name: format!("MLEADER_{index}"),
                        text: text_joined,
                        position_mm: position,
                        layer,
                    });
                }
                "HATCH" => {
                    let pattern = entity.first(2).unwrap_or("").to_owned();
                    self.refusals.push(format!(
                        "DXF HATCH on layer {layer} ignored: hatch pattern '{}' is not converted",
                        if pattern.is_empty() {
                            "SOLID"
                        } else {
                            &pattern
                        }
                    ));
                }
                "BLOCK" | "ENDBLK" | "SEQEND" | "VERTEX" | "ATTDEF" => {}
                other => {
                    self.refusals.push(format!(
                        "DXF entity {other} on layer {layer} refused: entity is not supported"
                    ));
                }
            }
            i += 1;
        }
    }

    fn add_polyline(
        &mut self,
        layer: &str,
        vertices: &[(Vec2, f64)],
        closed: bool,
        meta: Option<&str>,
        xform: &DxfXform,
        shapes: &mut Vec<RawShape>,
    ) {
        if vertices.is_empty() {
            return;
        }
        let mut points: Vec<Vec2> = Vec::new();
        let count = vertices.len();
        let segments = if closed {
            count
        } else {
            count.saturating_sub(1)
        };
        let mut arc_segments = 0usize;
        for index in 0..count {
            let (a, bulge) = vertices[index];
            points.push(xform.apply(a));
            if index >= segments {
                continue;
            }
            let (b, _) = vertices[(index + 1) % count];
            let tolerance = self.arc_tolerance_mm;
            if bulge.abs() > 1e-12 {
                arc_segments += 1;
                let arc = bulge_arc_points(a, b, bulge, tolerance);
                for p in arc {
                    points.push(xform.apply(p));
                }
            } else if index + 1 < count {
                points.push(xform.apply(b));
            }
        }
        if closed && points.len() >= 2 && points[0].distance(*points.last().unwrap()) <= 1e-6 {
            points.pop();
        }
        if arc_segments > 0 {
            self.approximations.push(format!(
                "DXF LWPOLYLINE/POLYLINE bulge arcs on layer {layer}: {arc_segments} arc(s) approximated by points, sagitta <= {:.2} mm",
                self.arc_tolerance_mm
            ));
        }
        push_dxf_shape(shapes, layer, points, closed, meta);
    }

    fn spline_points(
        &mut self,
        entity: &DxfEntity,
        xform: &DxfXform,
        layer: &str,
    ) -> Option<Vec<Vec2>> {
        let degree = entity.int(71, 3).clamp(1, 10) as usize;
        let mut control: Vec<Vec2> = Vec::new();
        let mut x: Option<f64> = None;
        let mut knots: Vec<f64> = Vec::new();
        for (code, value) in &entity.tags {
            match *code {
                10 => x = value.parse::<f64>().ok(),
                20 => {
                    if let (Some(px), Ok(py)) = (x.take(), value.parse::<f64>()) {
                        control.push(Vec2::new(px, py));
                    }
                }
                40 => {
                    if let Ok(k) = value.parse::<f64>() {
                        knots.push(k);
                    }
                }
                _ => {}
            }
        }
        if control.len() <= degree || control.len() < 2 {
            self.refusals.push(format!(
                "DXF SPLINE on layer {layer} refused: not enough control points for degree {degree}"
            ));
            return None;
        }
        let n = control.len();
        if knots.len() != n + degree + 1 {
            knots = (0..=degree)
                .map(|_| 0.0)
                .chain((1..n - degree).map(|i| i as f64))
                .chain((0..=degree).map(|_| (n - degree) as f64))
                .collect();
        }
        let mut local: Vec<Vec2> = Vec::new();
        let eps = 1e-9;
        for span in degree..n {
            let u0 = knots[span];
            let u1 = knots[span + 1];
            if u1 - u0 <= eps {
                continue;
            }
            let start = (u0 + eps).min(u1);
            let end = (u1 - eps).max(start);
            let p0 = bspline_eval(&control, &knots, degree, start);
            let p1 = bspline_eval(&control, &knots, degree, end);
            if local.is_empty() {
                local.push(p0);
            }
            let mut stack = vec![(start, p0, end, p1, 0usize)];
            while let Some((a, pa, b, pb, level)) = stack.pop() {
                let mid = (a + b) * 0.5;
                let pm = bspline_eval(&control, &knots, degree, mid);
                let q1 = bspline_eval(&control, &knots, degree, a + (b - a) * 0.25);
                let q3 = bspline_eval(&control, &knots, degree, a + (b - a) * 0.75);
                let deviation = pm
                    .distance((pa + pb) * 0.5)
                    .max(q1.distance(pa * 0.75 + pb * 0.25))
                    .max(q3.distance(pa * 0.25 + pb * 0.75));
                if level >= 8 || deviation <= self.spline_tolerance_mm || b - a <= eps {
                    for p in [q1, pm, q3, pb] {
                        if local
                            .last()
                            .map(|last| last.distance(p) > 1e-9)
                            .unwrap_or(true)
                        {
                            local.push(p);
                        }
                    }
                } else {
                    stack.push((mid, pm, b, pb, level + 1));
                    stack.push((a, pa, mid, pm, level + 1));
                }
            }
        }
        local.dedup_by(|a, b| a.distance(*b) <= 1e-9);
        if local.len() < 2 {
            self.refusals.push(format!(
                "DXF SPLINE on layer {layer} refused: approximation produced fewer than 2 points"
            ));
            return None;
        }
        let point_count = local.len();
        self.approximations.push(format!(
            "DXF SPLINE on layer {layer}: degree {degree}, {n} control points approximated with {point_count} points, max deviation <= {:.2} mm",
            self.spline_tolerance_mm
        ));
        Some(local.into_iter().map(|p| xform.apply(p)).collect())
    }
}

fn bspline_eval(control: &[Vec2], knots: &[f64], degree: usize, u: f64) -> Vec2 {
    let n = control.len();
    let mut span = degree;
    for candidate in degree..n {
        if knots[candidate] <= u && u <= knots[candidate + 1] {
            span = candidate;
            if u < knots[candidate + 1] || candidate + 2 >= knots.len() {
                break;
            }
        }
    }
    let mut d: Vec<Vec2> = (0..=degree)
        .map(|j| control[(span + j).saturating_sub(degree).min(n - 1)])
        .collect();
    for r in 1..=degree {
        for j in (r..=degree).rev() {
            let left = span + j - degree;
            let right = span + 1 + j - r;
            let denom = knots[right] - knots[left];
            let alpha = if denom.abs() <= 1e-12 {
                0.0
            } else {
                (u - knots[left]) / denom
            };
            d[j] = d[j - 1] * (1.0 - alpha) + d[j] * alpha;
        }
    }
    d[degree]
}

fn bulge_arc_points(a: Vec2, b: Vec2, bulge: f64, tolerance: f64) -> Vec<Vec2> {
    let chord = b - a;
    let len = chord.length();
    if len <= 1e-12 {
        return vec![b];
    }
    let theta = 4.0 * bulge.atan();
    let half = theta * 0.5;
    let sin_half = half.sin();
    if sin_half.abs() <= 1e-12 {
        return vec![b];
    }
    let radius = (len / (2.0 * sin_half)).abs();
    let perp = Vec2::new(-chord.y / len, chord.x / len);
    let mid = (a + b) * 0.5;
    let center = mid + perp * (len * (1.0 - bulge * bulge) / (4.0 * bulge));
    let start_angle = (a.y - center.y).atan2(a.x - center.x);
    let tol = tolerance.max(1e-4).min(radius * 0.5);
    let step_angle = 2.0 * (1.0 - (tol / radius).min(1.0)).acos().max(1e-6);
    let segments = ((theta.abs() / step_angle).ceil() as usize).clamp(2, 512);
    let mut points = Vec::with_capacity(segments);
    for step in 1..=segments {
        let t = step as f64 / segments as f64;
        let angle = start_angle + theta * t;
        points.push(center + Vec2::new(radius * angle.cos(), radius * angle.sin()));
    }
    if let Some(last) = points.last_mut() {
        *last = b;
    }
    points
}

fn parse_meta_fields(meta: &str) -> (String, std::collections::HashMap<String, String>) {
    let meta = meta.trim();
    let (tag, rest) = match meta.find(char::is_whitespace) {
        Some(index) => (&meta[..index], &meta[index..]),
        None => (meta, ""),
    };
    let mut fields = std::collections::HashMap::new();
    for part in rest.split(';') {
        if let Some((key, value)) = part.split_once('=') {
            fields.insert(key.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    (tag.trim().to_owned(), fields)
}

fn push_dxf_shape(
    shapes: &mut Vec<RawShape>,
    layer: &str,
    mut points: Vec<Vec2>,
    closed: bool,
    meta: Option<&str>,
) {
    let lower = layer.to_ascii_lowercase();
    let clean_name = layer
        .strip_prefix("PIECE_")
        .or_else(|| layer.strip_prefix("piece_"))
        .or_else(|| layer.strip_prefix("MUSLIN_PIECE_"))
        .unwrap_or(layer)
        .trim()
        .to_owned();
    let meta_fields = meta.map(parse_meta_fields);
    if lower.contains("notch") {
        let mut fields: Option<std::collections::HashMap<String, String>> = None;
        if let Some((tag, parsed)) = &meta_fields {
            if tag == "MUSLIN_NOTCH" {
                fields = Some(parsed.clone());
            }
        }
        if fields.is_none() && lower.starts_with("muslin_notch") {
            let mut parsed = std::collections::HashMap::new();
            for token in layer.split('_').skip(2) {
                let mut chars = token.chars();
                let key = match chars.next() {
                    Some('I') => "id",
                    Some('P') => "piece",
                    Some('S') => "segment",
                    Some('K') => "kind",
                    Some('T') => "t",
                    Some('D') => "depth_mm",
                    Some('L') => "label",
                    _ => continue,
                };
                let value: String = chars.collect();
                if !value.is_empty() && value != "-" {
                    parsed.insert(key.to_owned(), value.replace('~', " "));
                }
            }
            if parsed.contains_key("t") || parsed.contains_key("kind") {
                fields = Some(parsed);
            }
        }
        if let Some(fields) = fields {
            let kind = fields
                .get("kind")
                .and_then(|value| value.parse::<NotchKind>().ok())
                .unwrap_or_default();
            let t = fields
                .get("t")
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(0.5);
            let depth_mm = fields
                .get("depth_mm")
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(8.0);
            shapes.push(RawShape {
                name: "Notch".to_owned(),
                role: RawRole::Notch {
                    id: fields.get("id").cloned(),
                    piece_ref: fields
                        .get("piece")
                        .cloned()
                        .or_else(|| extract_piece_ref(&lower)),
                    segment: fields.get("segment").cloned(),
                    t,
                    kind,
                    depth_mm,
                    label: fields.get("label").cloned().filter(|v| !v.is_empty()),
                },
                points,
            });
        }
        return;
    }
    if lower.contains("seam_allowance") || lower.contains("seam-allowance") {
        if let Some((tag, fields)) = &meta_fields {
            if tag == "MUSLIN_SA" {
                let mm = fields
                    .get("allow_mm")
                    .and_then(|value| value.parse::<f64>().ok())
                    .unwrap_or(0.0);
                let edges = parse_edge_allowances(fields.get("edges").map(String::as_str));
                shapes.push(RawShape {
                    name: "Seam allowance".to_owned(),
                    role: RawRole::Allowance {
                        piece_ref: fields
                            .get("piece")
                            .cloned()
                            .or_else(|| extract_piece_ref(&lower)),
                        segment: fields.get("segment").cloned().filter(|v| !v.is_empty()),
                        mm,
                        edges,
                    },
                    points,
                });
            }
        }
        return;
    }
    if lower.contains("hole") {
        if points.len() >= 3 {
            shapes.push(RawShape {
                name: "Hole".to_owned(),
                role: RawRole::Hole {
                    piece_ref: extract_piece_ref(&lower),
                },
                points,
            });
        }
    } else if lower.contains("grain") {
        if points.len() >= 2 {
            shapes.push(RawShape {
                name: "Grain line".to_owned(),
                role: RawRole::Grain {
                    piece_ref: extract_piece_ref(&lower),
                },
                points,
            });
        }
    } else if lower.starts_with("muslin_") && !lower.contains("piece") {
        // Seam, internal, dart, and pleat layers are drawing metadata; ignored.
    } else if (lower.starts_with("piece") || (!lower.contains("hole") && !lower.contains("grain")))
        && (closed || points.len() >= 3)
        && points.len() >= 3
    {
        let first = points[0];
        if first.distance(*points.last().unwrap()) <= 1e-6 {
            points.pop();
        }
        let name = meta_fields
            .as_ref()
            .filter(|(tag, _)| tag == "MUSLIN_PIECE")
            .and_then(|(_, fields)| fields.get("id").cloned())
            .filter(|value| !value.is_empty())
            .unwrap_or(clean_name);
        shapes.push(RawShape {
            name,
            role: RawRole::Piece,
            points,
        });
    }
}

fn extract_piece_ref(layer_lower: &str) -> Option<String> {
    let separators = ['_', '-', ':'];
    let tokens: Vec<&str> = layer_lower.split(|c| separators.contains(&c)).collect();
    tokens
        .iter()
        .find(|token| {
            !matches!(
                **token,
                "hole"
                    | "grain"
                    | "grainline"
                    | "piece"
                    | "layer"
                    | "cut"
                    | "muslin"
                    | "notch"
                    | "seam"
                    | "allowance"
                    | "internal"
                    | "dart"
                    | "pleat"
            )
        })
        .map(|token| (*token).to_owned())
}

/// Metadata present in the source that this importer deliberately ignores.
/// The list is sorted and de-duplicated; it names every ignored item by kind and key.
fn ignored_metadata(source: &str, format: PatternFormat) -> Vec<String> {
    match format {
        PatternFormat::Svg => ignored_svg_metadata(source),
        PatternFormat::Dxf => ignored_dxf_metadata(source),
    }
}

fn ignored_svg_metadata(source: &str) -> Vec<String> {
    let mut ignored: BTreeSet<String> = BTreeSet::new();
    let recognized_attrs = [
        "data-name",
        "data-role",
        "data-piece",
        "data-layer",
        "data-piece-id",
        "data-piece-name",
        "data-line-id",
        "data-line-name",
        "data-kind",
        "data-json",
        "data-notch-id",
        "data-segment-id",
        "data-t",
        "data-depth-mm",
        "data-label",
        "data-allowance-mm",
        "data-edge-allowances",
        "data-pleat-id",
        "data-width",
        "data-depth",
        "data-seam-id",
        "data-seam-name",
        "data-segment-indices",
        "data-schema",
        "data-annotation-id",
        "data-annotation-name",
    ];
    let presentation = [
        "fill",
        "stroke",
        "stroke-width",
        "stroke-dasharray",
        "stroke-linecap",
        "opacity",
        "transform",
    ];
    let ignored_elements = [
        "text",
        "style",
        "desc",
        "image",
        "use",
        "symbol",
        "clippath",
        "mask",
        "filter",
        "script",
        "foreignobject",
    ];
    let mut index = 0usize;
    while let Some(rel) = source[index..].find('<') {
        let start = index + rel;
        let Some(end_rel) = source[start..].find('>') else {
            break;
        };
        let end = start + end_rel;
        let tag = source[start + 1..end].trim();
        index = end + 1;
        if tag.starts_with('!') || tag.starts_with('?') || tag.starts_with('/') {
            continue;
        }
        let tag = tag.trim_end_matches('/').trim();
        let name_end = tag.find(|c: char| c.is_whitespace()).unwrap_or(tag.len());
        let tag_name = tag[..name_end].to_ascii_lowercase();
        let attrs = parse_attrs(&tag[name_end..]);
        if tag_name == "text"
            && attrs
                .get("class")
                .map(|class| {
                    class
                        .split_whitespace()
                        .any(|part| part.eq_ignore_ascii_case("muslin-annotation"))
                })
                .unwrap_or(false)
        {
            continue;
        }
        if ignored_elements.contains(&tag_name.as_str()) || tag_name == "title" {
            ignored.insert(format!("SVG element {tag_name}"));
        }
        if tag_name == "metadata" && !tag.contains("muslin-pattern-json") {
            ignored.insert("SVG metadata element (not the Muslin pattern JSON)".to_owned());
        }
        if matches!(
            tag_name.as_str(),
            "path" | "polygon" | "polyline" | "line" | "rect" | "circle"
        ) {
            for key in attrs.keys() {
                if key.starts_with("data-") && !recognized_attrs.contains(&key.as_str()) {
                    ignored.insert(format!("SVG attribute {key}"));
                }
                if presentation.contains(&key.as_str()) {
                    ignored.insert(format!("SVG presentation attribute {key}"));
                }
            }
        }
    }
    ignored.into_iter().collect()
}

fn ignored_dxf_metadata(source: &str) -> Vec<String> {
    let lines: Vec<&str> = source.lines().collect();
    let mut pairs: Vec<(i32, String)> = Vec::new();
    let mut i = 0usize;
    while i + 1 < lines.len() {
        if let Ok(code) = lines[i].trim().parse::<i32>() {
            pairs.push((code, lines[i + 1].trim().to_owned()));
            i += 2;
        } else {
            i += 1;
        }
    }
    let mut ignored: BTreeSet<String> = BTreeSet::new();
    let mut section = String::new();
    let mut current_entity = String::new();
    let mut index = 0usize;
    while index < pairs.len() {
        let (code, value) = &pairs[index];
        match *code {
            0 => {
                let upper = value.to_ascii_uppercase();
                if upper == "SECTION" {
                    section.clear();
                    if let Some((next_code, next_value)) = pairs.get(index + 1) {
                        if *next_code == 2 {
                            section = next_value.to_ascii_uppercase();
                        }
                    }
                } else if upper == "ENDSEC" {
                    section.clear();
                } else if section == "ENTITIES"
                    && !matches!(
                        upper.as_str(),
                        "LWPOLYLINE"
                            | "POLYLINE"
                            | "VERTEX"
                            | "SEQEND"
                            | "LINE"
                            | "CIRCLE"
                            | "SPLINE"
                            | "INSERT"
                            | "MINSERT"
                            | "ARRAY"
                            | "ATTRIB"
                            | "DIMENSION"
                            | "LEADER"
                            | "MLEADER"
                            | "BLOCK"
                            | "ENDBLK"
                            | "TEXT"
                            | "MTEXT"
                    )
                {
                    ignored.insert(format!("DXF entity {upper}"));
                }
                current_entity = upper;
            }
            2 if section.is_empty() || section == "HEADER" => {}
            9 if section == "HEADER" && value != "$INSUNITS" => {
                ignored.insert(format!("DXF header {value}"));
            }
            8 if section == "ENTITIES" => {
                let lower = value.to_ascii_lowercase();
                if lower.starts_with("muslin_")
                    && !lower.contains("piece")
                    && !lower.contains("hole")
                    && !lower.contains("grain")
                    && !lower.contains("notch")
                    && !lower.contains("allowance")
                    && !lower.contains("annotation")
                {
                    ignored.insert(format!("DXF layer {value}"));
                }
            }
            62 | 6 | 38 | 39 | 43 | 210 | 370
                if section == "ENTITIES" && !current_entity.is_empty() =>
            {
                ignored.insert(format!("DXF group code {code}"));
            }
            _ => {}
        }
        index += 1;
    }
    ignored.into_iter().collect()
}
