//! Pattern import for SVG and ASCII DXF files.
//!
//! Each closed outline becomes one pattern piece. Holes are closed cut-line loops stored as
//! [`InternalLineKind::Hole`] internal lines, grain lines become [`InternalLineKind::Grainline`]
//! internal lines, and matching piece edges (same length within 0.5 mm) become seam lines with
//! [`crate::pattern::SewingRelation`] entries. All geometry is converted to millimetres.

use crate::error::{MuslinError, Result};
use crate::math::Vec2;
use crate::pattern::{
    BezierPath, InternalLine, InternalLineKind, NotchKind, PathSegment, Pattern, PatternPiece,
    Pleat, SeamAllowanceRule, SeamLine, SeamRef, SegmentGeometry, SewingRelation, UNITS_MM,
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
            import_report(&pattern, format, "mm", options.scale, elapsed, ignored),
        ));
    }
    if format == PatternFormat::Svg && source.contains("muslin-piece") {
        let mut pattern = parse_muslin_svg_pattern(source, name, options)?;
        finalize_metadata_pattern(&mut pattern, name, options)?;
        let ignored = ignored_metadata(source, format);
        let elapsed = elapsed_ms();
        return Ok((
            pattern.clone(),
            import_report(&pattern, format, "mm", options.scale, elapsed, ignored),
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
        import_report(&pattern, format, &raw.source_units, scale, elapsed, ignored),
    ))
}

fn import_report(
    pattern: &Pattern,
    format: PatternFormat,
    source_units: &str,
    mm_per_unit: f64,
    elapsed_ms: f64,
    ignored_metadata: Vec<String>,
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
    };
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

fn parse_dxf(source: &str) -> Result<RawFile> {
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
    let mut source_units = "mm".to_owned();
    let mut mm_per_unit = 1.0_f64;
    let mut shapes = Vec::new();
    let mut in_entities = false;
    let mut pending_lwpoly: Option<(String, bool, Vec<Vec2>)> = None;
    let mut in_poly = false;
    let mut poly_layer = String::new();
    let mut poly_closed = false;
    let mut poly_points: Vec<Vec2> = Vec::new();
    let mut vertex_x: Option<f64> = None;
    let mut vertex_y: Option<f64> = None;
    let mut current_layer = String::new();
    let mut current_entity = String::new();
    let mut entity_meta: Option<String> = None;
    let mut line_start: Option<Vec2> = None;
    let mut line_end: Option<Vec2> = None;
    let mut circle_center: Option<Vec2> = None;
    let mut circle_radius: Option<f64> = None;
    let mut lw_x: Option<f64> = None;
    let mut lw_y: Option<f64> = None;
    let mut index = 0usize;
    while index < pairs.len() {
        let (code, value) = &pairs[index];
        match *code {
            0 => {
                // Flush previous entity.
                if in_entities {
                    if current_entity == "LWPOLYLINE" {
                        if let Some(x) = lw_x.take() {
                            let y = lw_y.take().unwrap_or(0.0);
                            if let Some(entry) = pending_lwpoly.as_mut() {
                                entry.2.push(Vec2::new(x, y));
                            }
                        }
                        if let Some((layer, closed, mut points)) = pending_lwpoly.take() {
                            if points.len() >= 2 {
                                let first = points[0];
                                if first.distance(*points.last().unwrap()) > 1e-6 {
                                    if closed {
                                        points.push(first);
                                    }
                                } else {
                                    points.pop();
                                }
                                push_dxf_shape(
                                    &mut shapes,
                                    &layer,
                                    points,
                                    closed,
                                    entity_meta.take().as_deref(),
                                );
                            }
                        }
                    } else if current_entity == "VERTEX" {
                        if let (Some(x), Some(y)) = (vertex_x.take(), vertex_y.take()) {
                            if in_poly {
                                poly_points.push(Vec2::new(x, y));
                            }
                        }
                    } else if current_entity == "LINE" {
                        if let (Some(a), Some(b)) = (line_start.take(), line_end.take()) {
                            let layer = current_layer.clone();
                            push_dxf_shape(
                                &mut shapes,
                                &layer,
                                vec![a, b],
                                false,
                                entity_meta.take().as_deref(),
                            );
                        }
                    } else if current_entity == "CIRCLE" {
                        if let (Some(center), Some(radius)) =
                            (circle_center.take(), circle_radius.take())
                        {
                            let points: Vec<Vec2> = (0..24)
                                .map(|step| {
                                    let a = std::f64::consts::TAU * step as f64 / 24.0;
                                    center + Vec2::new(radius * a.cos(), radius * a.sin())
                                })
                                .collect();
                            push_dxf_shape(&mut shapes, &current_layer, points, true, None);
                        }
                    }
                }
                let upper = value.to_ascii_uppercase();
                entity_meta = None;
                if upper == "ENDSEC" {
                    if in_poly {
                        if poly_points.len() >= 3 {
                            push_dxf_shape(
                                &mut shapes,
                                &poly_layer,
                                poly_points.clone(),
                                poly_closed,
                                None,
                            );
                        }
                        in_poly = false;
                        poly_points.clear();
                    }
                    in_entities = false;
                } else if upper == "SECTION" {
                    // next code 2 names the section
                } else {
                    current_entity = upper.clone();
                    if upper == "LWPOLYLINE" {
                        pending_lwpoly = Some((String::new(), false, Vec::new()));
                        lw_x = None;
                        lw_y = None;
                    } else if upper == "POLYLINE" {
                        in_poly = true;
                        poly_layer.clear();
                        poly_closed = false;
                        poly_points.clear();
                    } else if upper == "SEQEND" {
                        if in_poly {
                            if poly_points.len() >= 3 {
                                push_dxf_shape(
                                    &mut shapes,
                                    &poly_layer,
                                    poly_points.clone(),
                                    poly_closed,
                                    None,
                                );
                            }
                            in_poly = false;
                            poly_points.clear();
                        }
                    } else if upper == "LINE" {
                        current_layer.clear();
                        line_start = None;
                        line_end = None;
                    } else if upper == "CIRCLE" {
                        current_layer.clear();
                        circle_center = None;
                        circle_radius = None;
                    }
                }
            }
            2 => {
                if value.eq_ignore_ascii_case("ENTITIES") {
                    in_entities = true;
                }
            }
            1 if in_entities && current_entity == "LINE" => {}
            1000 if in_entities => {
                entity_meta = Some(value.clone());
            }
            8 => {
                current_layer = value.clone();
                if pending_lwpoly.is_some() {
                    if let Some(entry) = pending_lwpoly.as_mut() {
                        entry.0 = value.clone();
                    }
                }
                if in_poly {
                    poly_layer = value.clone();
                }
            }
            70 => {
                if let Some(entry) = pending_lwpoly.as_mut() {
                    if let Ok(flags) = value.parse::<i32>() {
                        entry.1 = flags & 1 != 0;
                    }
                }
                if in_poly {
                    if let Ok(flags) = value.parse::<i32>() {
                        poly_closed = flags & 1 != 0;
                    }
                } else if current_entity == "LWPOLYLINE" {
                    if let Some(entry) = pending_lwpoly.as_mut() {
                        if let Ok(flags) = value.parse::<i32>() {
                            entry.1 = flags & 1 != 0;
                        }
                    }
                }
            }
            9 if value == "$INSUNITS" => {
                if let Some((next_code, next_value)) = pairs.get(index + 1) {
                    if *next_code == 70 {
                        if let Ok(units) = next_value.parse::<i32>() {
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
            }
            10 => {
                if let Ok(x) = value.parse::<f64>() {
                    if current_entity == "LWPOLYLINE" {
                        lw_x = Some(x);
                    } else if current_entity == "VERTEX" {
                        vertex_x = Some(x);
                    } else if current_entity == "LINE" {
                        line_start = Some(Vec2::new(x, 0.0));
                    } else if current_entity == "CIRCLE" {
                        circle_center = Some(Vec2::new(x, 0.0));
                    }
                }
            }
            20 => {
                if let Ok(y) = value.parse::<f64>() {
                    if current_entity == "LWPOLYLINE" {
                        lw_y = Some(y);
                        if let (Some(x), Some(entry)) = (lw_x.take(), pending_lwpoly.as_mut()) {
                            entry.2.push(Vec2::new(x, y));
                            lw_x = None;
                            lw_y = None;
                        }
                    } else if current_entity == "VERTEX" {
                        vertex_y = Some(y);
                    } else if current_entity == "LINE" {
                        if let Some(start) = line_start.as_mut() {
                            start.y = y;
                        }
                    } else if current_entity == "CIRCLE" {
                        if let Some(center) = circle_center.as_mut() {
                            center.y = y;
                        }
                    }
                }
            }
            11 => {
                if current_entity == "LINE" {
                    if let Ok(x) = value.parse::<f64>() {
                        line_end = Some(Vec2::new(x, 0.0));
                    }
                }
            }
            21 => {
                if current_entity == "LINE" {
                    if let (Ok(y), Some(end)) = (value.parse::<f64>(), line_end.as_mut()) {
                        end.y = y;
                    }
                }
            }
            40 if current_entity == "CIRCLE" => {
                if let Ok(radius) = value.parse::<f64>() {
                    circle_radius = Some(radius);
                }
            }
            _ => {}
        }
        index += 1;
    }
    if shapes.is_empty() {
        return Err(import_error("DXF contains no pattern outlines"));
    }
    Ok(RawFile {
        source_units,
        mm_per_unit,
        shapes,
    })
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
        .trim_start_matches("PIECE_")
        .trim_start_matches("piece_")
        .trim()
        .to_owned();
    let meta_fields = meta.map(parse_meta_fields);
    if lower.contains("notch") {
        if let Some((tag, fields)) = &meta_fields {
            if tag == "MUSLIN_NOTCH" {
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
                        "LWPOLYLINE" | "POLYLINE" | "VERTEX" | "SEQEND" | "LINE" | "CIRCLE"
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
                {
                    ignored.insert(format!("DXF layer {value}"));
                }
            }
            62 | 6 | 38 | 39 | 42 | 43 | 210 | 370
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
