//! Pattern export to SVG and ASCII DXF.
//!
//! Export is the counterpart of [`crate::pattern_import`]: outlines, seam lines, internal
//! lines, full darts, and pleats are drawn as ordinary vector geometry so other tools can
//! open the files. The exported files also carry the complete `.muslin` pattern as embedded
//! metadata (an SVG `<metadata>` element and DXF group-code 999 comments), so importing an
//! exported file with `muslin_core::import_pattern_str` restores every entity exactly,
//! including dart and pleat edits.

use crate::error::{MuslinError, Result};
use crate::math::Vec2;
use crate::pattern::{BezierPath, InternalLineKind, Pattern, Pleat, SegmentGeometry};
use serde_json::json;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

fn fmt_num(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_owned();
    }
    let rounded = (value * 1000.0).round() / 1000.0;
    let mut text = format!("{rounded}");
    if text == "-0" {
        text = "0".to_owned();
    }
    text
}

/// Escape text for use inside an XML attribute or text node.
pub(crate) fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

/// Reverse [`xml_escape`].
pub(crate) fn xml_unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        let Some(end) = rest.find(';') else {
            out.push_str(rest);
            return out;
        };
        let entity = &rest[1..end];
        match entity {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ => {
                out.push_str(&rest[..=end]);
            }
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn path_to_svg_d(path: &BezierPath) -> String {
    let mut d = format!("M {} {}", fmt_num(path.start.x), fmt_num(path.start.y));
    for segment in &path.segments {
        match &segment.geometry {
            SegmentGeometry::Line { to } => {
                let _ = write!(d, " L {} {}", fmt_num(to.x), fmt_num(to.y));
            }
            SegmentGeometry::Cubic { c1, c2, to } => {
                let _ = write!(
                    d,
                    " C {} {} {} {} {} {}",
                    fmt_num(c1.x),
                    fmt_num(c1.y),
                    fmt_num(c2.x),
                    fmt_num(c2.y),
                    fmt_num(to.x),
                    fmt_num(to.y)
                );
            }
        }
    }
    if path.closed {
        d.push_str(" Z");
    }
    d
}

fn line_d(a: Vec2, b: Vec2) -> String {
    format!(
        "M {} {} L {} {}",
        fmt_num(a.x),
        fmt_num(a.y),
        fmt_num(b.x),
        fmt_num(b.y)
    )
}

fn push_pair(out: &mut String, code: i32, value: &str) {
    let _ = writeln!(out, "{code}");
    let _ = writeln!(out, "{value}");
}

fn push_lwpoly(out: &mut String, layer: &str, points: &[Vec2], closed: bool) {
    if points.len() < 2 {
        return;
    }
    push_pair(out, 0, "LWPOLYLINE");
    push_pair(out, 8, layer);
    push_pair(out, 90, &points.len().to_string());
    push_pair(out, 70, if closed { "1" } else { "0" });
    for point in points {
        push_pair(out, 10, &fmt_num(point.x));
        push_pair(out, 20, &fmt_num(point.y));
    }
}

fn push_line(out: &mut String, layer: &str, a: Vec2, b: Vec2) {
    push_pair(out, 0, "LINE");
    push_pair(out, 8, layer);
    push_pair(out, 10, &fmt_num(a.x));
    push_pair(out, 20, &fmt_num(a.y));
    push_pair(out, 30, "0.0");
    push_pair(out, 11, &fmt_num(b.x));
    push_pair(out, 21, &fmt_num(b.y));
    push_pair(out, 31, "0.0");
}

/// Bounding box of every exported entity, `(min_x, min_y, max_x, max_y)`.
fn pattern_bounds(pattern: &Pattern) -> (f64, f64, f64, f64) {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut include = |point: Vec2| {
        if point.is_finite() {
            min_x = min_x.min(point.x);
            min_y = min_y.min(point.y);
            max_x = max_x.max(point.x);
            max_y = max_y.max(point.y);
        }
    };
    for piece in &pattern.pieces {
        for point in piece.outline.flatten(0.5) {
            include(point);
        }
        let allowances = crate::markings::effective_allowances(pattern, piece);
        if let Ok(offset) = crate::markings::offset_piece_outline(piece, &allowances, 0.5) {
            for point in offset.ring {
                include(point);
            }
        }
        for notch in &pattern.notches {
            if notch.piece == piece.id {
                if let Some(geometry) = crate::markings::notch_geometry(piece, notch, 0.2) {
                    include(geometry.point);
                    for (a, b) in geometry.lines {
                        include(a);
                        include(b);
                    }
                }
            }
        }
        for line in &piece.internal_lines {
            for point in line.path.flatten(0.5) {
                include(point);
            }
            if let Some(dart) = line.dart {
                include(dart.apex);
                include(dart.leg_a);
                include(dart.leg_b);
            }
        }
    }
    for annotation in &pattern.annotations {
        let pos = annotation.position_mm;
        include(pos);
        // Estimated 3.5 mm text box: 0.6 em average advance, 0.8 em ascender, 0.4 em descender.
        let width = annotation.text.chars().count() as f64 * 3.5 * 0.6;
        include(Vec2::new(pos.x + width, pos.y + 3.5 * 0.4));
        include(Vec2::new(pos.x, pos.y - 3.5 * 0.8));
    }
    for pleat in &pattern.pleats {
        include(pleat.start);
        include(pleat.end);
        let direction = pleat.end - pleat.start;
        let length = direction.length();
        if length > 1e-9 {
            let normal = Vec2::new(-direction.y, direction.x) * (1.0 / length);
            let offsets = [
                -pleat.width_mm * 0.5,
                pleat.width_mm * 0.5,
                pleat.width_mm * pleat.count.saturating_sub(1) as f64,
            ];
            for offset in offsets {
                include(pleat.start + normal * offset);
                include(pleat.end + normal * offset);
            }
        }
    }
    for tack in &pattern.tacks {
        include(tack.at_a);
        match &tack.target {
            crate::pattern::TackTarget::Point { at, .. } => include(*at),
            crate::pattern::TackTarget::Line { start, end, .. } => {
                include(*start);
                include(*end);
            }
            crate::pattern::TackTarget::Edge { .. } => {}
        }
    }
    if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
        return (0.0, 0.0, 100.0, 100.0);
    }
    (min_x, min_y, max_x, max_y)
}

/// Export a pattern to a standalone SVG 1.1 document (millimetres).
///
/// The SVG draws outlines, seam lines, internal lines, dart wedges, and pleat lines with
/// `muslin-*` classes and `data-*` attributes, and embeds the full pattern JSON in a
/// `<metadata>` element so `import_pattern_str` can restore darts, pleats, and sewing.
pub fn export_pattern_svg(pattern: &Pattern) -> String {
    let (min_x, min_y, max_x, max_y) = pattern_bounds(pattern);
    let margin = 20.0;
    let view_x = min_x - margin;
    let view_y = min_y - margin;
    let width = (max_x - min_x) + margin * 2.0;
    let height = (max_y - min_y) + margin * 2.0;
    let mut svg = String::new();
    let _ = writeln!(svg, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" version=\"1.1\" width=\"{}mm\" height=\"{}mm\" viewBox=\"{} {} {} {}\">",
        fmt_num(width),
        fmt_num(height),
        fmt_num(view_x),
        fmt_num(view_y),
        fmt_num(width),
        fmt_num(height)
    );
    let _ = writeln!(svg, "  <title>{}</title>", xml_escape(&pattern.name));
    let _ = writeln!(
        svg,
        "  <g id=\"muslin-pattern\" data-schema=\"{}\" data-name=\"{}\">",
        pattern.schema_version,
        xml_escape(&pattern.name)
    );
    let _ = writeln!(
        svg,
        "    <g id=\"pieces\" fill=\"none\" stroke=\"#1f6feb\" stroke-width=\"0.6\">"
    );
    for piece in &pattern.pieces {
        let _ = writeln!(
            svg,
            "      <path class=\"muslin-piece\" data-piece-id=\"{}\" data-piece-name=\"{}\" data-layer=\"{}\" d=\"{}\"/>",
            xml_escape(&piece.id),
            xml_escape(&piece.name),
            piece.layer,
            path_to_svg_d(&piece.outline)
        );
    }
    let _ = writeln!(svg, "    </g>");
    let _ = writeln!(
        svg,
        "    <g id=\"seams\" fill=\"none\" stroke=\"#1a7f37\" stroke-width=\"0.5\" stroke-dasharray=\"3 2\">"
    );
    for piece in &pattern.pieces {
        for seam in &piece.seam_lines {
            let mut indices = Vec::new();
            let mut d = String::new();
            for (index, segment) in piece.outline.segments.iter().enumerate() {
                if seam.segment_ids.iter().any(|id| id == &segment.id) {
                    indices.push(index.to_string());
                    let from = if index == 0 {
                        piece.outline.start
                    } else {
                        piece.outline.segments[index - 1].geometry.to()
                    };
                    let to = segment.geometry.to();
                    if d.is_empty() {
                        let _ = write!(d, "M {} {}", fmt_num(from.x), fmt_num(from.y));
                    }
                    let _ = write!(d, " L {} {}", fmt_num(to.x), fmt_num(to.y));
                }
            }
            if d.is_empty() {
                continue;
            }
            let _ = writeln!(
                svg,
                "      <path class=\"muslin-seam\" data-piece-id=\"{}\" data-seam-id=\"{}\" data-seam-name=\"{}\" data-segment-indices=\"{}\" d=\"{}\"/>",
                xml_escape(&piece.id),
                xml_escape(&seam.id),
                xml_escape(&seam.name),
                indices.join(","),
                d
            );
        }
    }
    let _ = writeln!(svg, "    </g>");
    let _ = writeln!(
        svg,
        "    <g id=\"internals\" fill=\"none\" stroke=\"#57606a\" stroke-width=\"0.45\">"
    );
    for piece in &pattern.pieces {
        for line in &piece.internal_lines {
            if let Some(dart) = line.dart {
                let triangle = format!(
                    "M {} {} L {} {} L {} {} Z",
                    fmt_num(dart.apex.x),
                    fmt_num(dart.apex.y),
                    fmt_num(dart.leg_a.x),
                    fmt_num(dart.leg_a.y),
                    fmt_num(dart.leg_b.x),
                    fmt_num(dart.leg_b.y)
                );
                let mouth = dart.mouth_center();
                let center = line_d(dart.apex, mouth);
                let _ = writeln!(
                    svg,
                    "      <path class=\"muslin-dart\" data-piece-id=\"{}\" data-line-id=\"{}\" data-line-name=\"{}\" data-json=\"{}\" d=\"{}\"/>",
                    xml_escape(&piece.id),
                    xml_escape(&line.id),
                    xml_escape(&line.name),
                    xml_escape(&serde_json::to_string(line).unwrap_or_else(|_| "{}".to_owned())),
                    triangle
                );
                let _ = writeln!(
                    svg,
                    "      <path class=\"muslin-dart-center\" data-piece-id=\"{}\" data-line-id=\"{}\" d=\"{}\"/>",
                    xml_escape(&piece.id),
                    xml_escape(&line.id),
                    center
                );
                continue;
            }
            let kind = match line.kind {
                InternalLineKind::Guide => "guide",
                InternalLineKind::Dart => "dart",
                InternalLineKind::Grainline => "grainline",
                InternalLineKind::Hole => "hole",
            };
            let _ = writeln!(
                svg,
                "      <path class=\"muslin-internal\" data-piece-id=\"{}\" data-line-id=\"{}\" data-line-name=\"{}\" data-kind=\"{}\" d=\"{}\"/>",
                xml_escape(&piece.id),
                xml_escape(&line.id),
                xml_escape(&line.name),
                kind,
                path_to_svg_d(&line.path)
            );
        }
    }
    let _ = writeln!(svg, "    </g>");
    let _ = writeln!(
        svg,
        "    <g id=\"pleats\" fill=\"none\" stroke=\"#9a6700\" stroke-width=\"0.5\">"
    );
    for pleat in &pattern.pleats {
        let _ = writeln!(
            svg,
            "      <path class=\"muslin-pleat\" data-pleat-id=\"{}\" data-piece-id=\"{}\" data-name=\"{}\" data-width=\"{}\" data-depth=\"{}\" data-kind=\"{}\" data-count=\"{}\" data-json=\"{}\" d=\"{}\"/>",
            xml_escape(&pleat.id),
            xml_escape(&pleat.piece),
            xml_escape(&pleat.name),
            fmt_num(pleat.width_mm),
            fmt_num(pleat.depth_mm),
            pleat.kind.as_str(),
            pleat.count,
            xml_escape(&serde_json::to_string(pleat).unwrap_or_else(|_| "{}".to_owned())),
            line_d(pleat.start, pleat.end)
        );
    }
    let _ = writeln!(svg, "    </g>");
    let _ = writeln!(
        svg,
        "    <g id=\"seam-allowance\" fill=\"none\" stroke=\"#8250df\" stroke-width=\"0.45\" stroke-dasharray=\"2 1.5\">"
    );
    for piece in &pattern.pieces {
        let allowances = crate::markings::effective_allowances(pattern, piece);
        let offset =
            crate::markings::offset_piece_outline(piece, &allowances, 0.5).unwrap_or_else(|_| {
                crate::markings::OffsetOutline {
                    segments: Vec::new(),
                    ring: Vec::new(),
                    has_offset: false,
                }
            });
        if !offset.has_offset || offset.ring.len() < 3 {
            continue;
        }
        let mut d = String::new();
        for (index, point) in offset.ring.iter().enumerate() {
            if index == 0 {
                let _ = write!(d, "M {} {}", fmt_num(point.x), fmt_num(point.y));
            } else {
                let _ = write!(d, " L {} {}", fmt_num(point.x), fmt_num(point.y));
            }
        }
        d.push_str(" Z");
        let default_mm = crate::markings::piece_allowance(pattern, &piece.id);
        let edge_rules: Vec<String> = pattern
            .seam_allowances
            .iter()
            .filter(|rule| rule.piece == piece.id && rule.segment.is_some())
            .map(|rule| {
                format!(
                    "{}:{}",
                    rule.segment.as_deref().unwrap_or(""),
                    fmt_num(rule.allow_mm)
                )
            })
            .collect();
        let _ = writeln!(
            svg,
            "      <path class=\"muslin-seam-allowance\" data-piece-id=\"{}\" data-allowance-mm=\"{}\" data-edge-allowances=\"{}\" d=\"{}\"/>",
            xml_escape(&piece.id),
            fmt_num(default_mm),
            xml_escape(&edge_rules.join(",")),
            d
        );
    }
    let _ = writeln!(svg, "    </g>");
    let _ = writeln!(
        svg,
        "    <g id=\"notches\" fill=\"none\" stroke=\"#cf222e\" stroke-width=\"0.6\">"
    );
    for piece in &pattern.pieces {
        for notch in &pattern.notches {
            if notch.piece != piece.id {
                continue;
            }
            let Some(geometry) = crate::markings::notch_geometry(piece, notch, 0.2) else {
                continue;
            };
            let _ = writeln!(
                svg,
                "      <path class=\"muslin-notch\" data-notch-id=\"{}\" data-piece-id=\"{}\" data-segment-id=\"{}\" data-kind=\"{}\" data-t=\"{}\" data-depth-mm=\"{}\" data-label=\"{}\" d=\"{}\"/>",
                xml_escape(&notch.id),
                xml_escape(&notch.piece),
                xml_escape(&notch.segment),
                notch.kind.as_str(),
                fmt_num(notch.t),
                fmt_num(notch.depth_mm),
                xml_escape(notch.label.as_deref().unwrap_or("")),
                crate::markings::notch_path_d(&geometry.lines)
            );
        }
    }
    let _ = writeln!(svg, "    </g>");
    let _ = writeln!(svg, "    <g id=\"annotations\">");
    for annotation in &pattern.annotations {
        let name = if annotation.name.trim().is_empty() {
            annotation.id.as_str()
        } else {
            annotation.name.as_str()
        };
        let _ = writeln!(
            svg,
            "      <text class=\"muslin-annotation\" id=\"{}\" data-annotation-id=\"{}\" data-annotation-name=\"{}\" data-layer=\"{}\" data-name=\"{}\" x=\"{}\" y=\"{}\" font-size=\"3.5\" fill=\"#57606a\">{}</text>",
            xml_escape(&annotation.id),
            xml_escape(&annotation.id),
            xml_escape(name),
            xml_escape(&annotation.layer),
            xml_escape(name),
            fmt_num(annotation.position_mm.x),
            fmt_num(annotation.position_mm.y),
            xml_escape(&annotation.text)
        );
    }
    let _ = writeln!(svg, "    </g>");
    let json = serde_json::to_string(pattern).unwrap_or_else(|_| "{}".to_owned());
    let _ = writeln!(
        svg,
        "    <metadata id=\"muslin-pattern-json\">{}</metadata>",
        xml_escape(&json)
    );
    let _ = writeln!(svg, "  </g>");
    let _ = writeln!(svg, "</svg>");
    svg
}

/// Export a pattern to ASCII DXF (AC1009, millimetres, `$INSUNITS` = 4).
///
/// Geometry is written as LWPOLYLINE and LINE entities on named `MUSLIN_*` layers, and the
/// complete pattern JSON is written as chunked group-code 999 comment lines so
/// `import_pattern_str` restores outlines, darts, pleats, and sewing exactly.
pub fn export_pattern_dxf(pattern: &Pattern) -> String {
    let mut dxf = String::new();
    push_pair(&mut dxf, 0, "SECTION");
    push_pair(&mut dxf, 2, "HEADER");
    push_pair(&mut dxf, 9, "$ACADVER");
    push_pair(&mut dxf, 1, "AC1009");
    push_pair(&mut dxf, 9, "$INSUNITS");
    push_pair(&mut dxf, 70, "4");
    push_pair(&mut dxf, 0, "ENDSEC");

    let dxf_layer_token = |value: &str| -> String {
        let mut out = String::new();
        for ch in value.chars() {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '.' {
                out.push(ch);
            } else if ch == ' ' {
                out.push('~');
            } else {
                out.push('-');
            }
        }
        if out.is_empty() {
            "-".to_owned()
        } else {
            out
        }
    };
    let piece_layers: Vec<(String, String)> = pattern
        .pieces
        .iter()
        .map(|piece| {
            (
                format!("PIECE_{}", dxf_layer_token(&piece.id)),
                "7".to_owned(),
            )
        })
        .collect();
    let mut notch_layers: Vec<(String, String)> = Vec::new();
    for piece in &pattern.pieces {
        for notch in &pattern.notches {
            if notch.piece != piece.id {
                continue;
            }
            let label = notch
                .label
                .as_deref()
                .map(dxf_layer_token)
                .unwrap_or_else(|| "-".to_owned());
            let layer = format!(
                "MUSLIN_NOTCH_I{}_P{}_S{}_K{}_T{}_D{}_L{}",
                dxf_layer_token(&notch.id),
                dxf_layer_token(&notch.piece),
                dxf_layer_token(&notch.segment),
                dxf_layer_token(notch.kind.as_str()),
                fmt_num(notch.t),
                fmt_num(notch.depth_mm),
                label
            );
            notch_layers.push((layer, "1".to_owned()));
        }
    }
    let annotation_layers: Vec<(String, String)> = pattern
        .annotations
        .iter()
        .map(|annotation| {
            let name = if annotation.name.trim().is_empty() {
                annotation.id.as_str()
            } else {
                annotation.name.as_str()
            };
            (
                format!("MUSLIN_ANNOTATION_{}", dxf_layer_token(name)),
                "2".to_owned(),
            )
        })
        .collect();
    let mut layers: Vec<(String, String)> = vec![
        ("MUSLIN_PIECE".to_owned(), "7".to_owned()),
        ("MUSLIN_SEAM".to_owned(), "3".to_owned()),
        ("MUSLIN_INTERNAL".to_owned(), "8".to_owned()),
        ("MUSLIN_GRAINLINE".to_owned(), "5".to_owned()),
        ("MUSLIN_HOLE".to_owned(), "8".to_owned()),
        ("MUSLIN_DART".to_owned(), "2".to_owned()),
        ("MUSLIN_PLEAT".to_owned(), "30".to_owned()),
        ("MUSLIN_SEAM_ALLOWANCE".to_owned(), "6".to_owned()),
        ("MUSLIN_NOTCH".to_owned(), "1".to_owned()),
    ];
    for (name, color) in piece_layers
        .iter()
        .chain(notch_layers.iter())
        .chain(annotation_layers.iter())
    {
        if !layers.iter().any(|(existing, _)| existing == name) {
            layers.push((name.clone(), color.clone()));
        }
    }
    push_pair(&mut dxf, 0, "SECTION");
    push_pair(&mut dxf, 2, "TABLES");
    push_pair(&mut dxf, 0, "TABLE");
    push_pair(&mut dxf, 2, "LAYER");
    push_pair(&mut dxf, 70, &layers.len().to_string());
    for (name, color) in &layers {
        push_pair(&mut dxf, 0, "LAYER");
        push_pair(&mut dxf, 2, name);
        push_pair(&mut dxf, 70, "0");
        push_pair(&mut dxf, 62, color);
        push_pair(&mut dxf, 6, "CONTINUOUS");
    }
    push_pair(&mut dxf, 0, "ENDTAB");
    push_pair(&mut dxf, 0, "ENDSEC");

    push_pair(&mut dxf, 0, "SECTION");
    push_pair(&mut dxf, 2, "ENTITIES");
    let json = serde_json::to_string(pattern).unwrap_or_else(|_| "{}".to_owned());
    push_pair(&mut dxf, 999, "MUSLIN_JSON:");
    let chars: Vec<char> = json.chars().collect();
    for chunk in chars.chunks(180) {
        let piece: String = chunk.iter().collect();
        push_pair(&mut dxf, 999, &format!("MUSLIN_JSON+:{piece}"));
    }

    for piece in &pattern.pieces {
        let mut outline: Vec<Vec2> = piece.outline.flatten(0.5);
        if outline.len() > 1
            && outline
                .first()
                .and_then(|a| outline.last().map(|b| a.distance(*b) <= 1e-6))
                .unwrap_or(false)
        {
            outline.pop();
        }
        let piece_layer = format!("PIECE_{}", dxf_layer_token(&piece.id));
        push_lwpoly(&mut dxf, &piece_layer, &outline, true);
        push_pair(&mut dxf, 1000, &format!("MUSLIN_PIECE id={}", piece.id));
        for seam in &piece.seam_lines {
            let mut points: Vec<Vec2> = Vec::new();
            for (index, segment) in piece.outline.segments.iter().enumerate() {
                if seam.segment_ids.iter().any(|id| id == &segment.id) {
                    let from = if index == 0 {
                        piece.outline.start
                    } else {
                        piece.outline.segments[index - 1].geometry.to()
                    };
                    if points.is_empty() {
                        points.push(from);
                    }
                    points.push(segment.geometry.to());
                }
            }
            push_lwpoly(&mut dxf, "MUSLIN_SEAM", &points, false);
        }
        for line_item in &piece.internal_lines {
            if let Some(dart) = line_item.dart {
                let mouth = dart.mouth_center();
                push_lwpoly(
                    &mut dxf,
                    "MUSLIN_DART",
                    &[dart.apex, dart.leg_a, dart.leg_b],
                    true,
                );
                push_line(&mut dxf, "MUSLIN_DART", dart.apex, mouth);
                continue;
            }
            let layer = match line_item.kind {
                InternalLineKind::Guide => "MUSLIN_INTERNAL",
                InternalLineKind::Dart => "MUSLIN_DART",
                InternalLineKind::Grainline => "MUSLIN_GRAINLINE",
                InternalLineKind::Hole => "MUSLIN_HOLE",
            };
            let points = line_item.path.flatten(0.5);
            if line_item.kind == InternalLineKind::Hole || line_item.path.closed {
                let mut pts = points;
                if pts.len() > 1
                    && pts
                        .first()
                        .and_then(|a| pts.last().map(|b| a.distance(*b) <= 1e-6))
                        .unwrap_or(false)
                {
                    pts.pop();
                }
                push_lwpoly(&mut dxf, layer, &pts, true);
            } else if points.len() >= 2 {
                for window in points.windows(2) {
                    push_line(&mut dxf, layer, window[0], window[1]);
                }
            }
        }
    }
    for piece in &pattern.pieces {
        let allowances = crate::markings::effective_allowances(pattern, piece);
        if let Ok(offset) = crate::markings::offset_piece_outline(piece, &allowances, 0.5) {
            if offset.has_offset && offset.ring.len() >= 3 {
                let mut ring = offset.ring;
                if ring.len() > 1
                    && ring
                        .first()
                        .and_then(|a| ring.last().map(|b| a.distance(*b) <= 1e-6))
                        .unwrap_or(false)
                {
                    ring.pop();
                }
                push_lwpoly(&mut dxf, "MUSLIN_SEAM_ALLOWANCE", &ring, true);
                let default_mm = crate::markings::piece_allowance(pattern, &piece.id);
                let edge_rules: Vec<String> = pattern
                    .seam_allowances
                    .iter()
                    .filter(|rule| rule.piece == piece.id && rule.segment.is_some())
                    .map(|rule| {
                        format!(
                            "{}:{}",
                            rule.segment.as_deref().unwrap_or(""),
                            fmt_num(rule.allow_mm)
                        )
                    })
                    .collect();
                push_pair(
                    &mut dxf,
                    1000,
                    &format!(
                        "MUSLIN_SA piece={};allow_mm={};edges={}",
                        piece.id,
                        fmt_num(default_mm),
                        edge_rules.join(",")
                    ),
                );
            }
        }
        for notch in &pattern.notches {
            if notch.piece != piece.id {
                continue;
            }
            let Some(geometry) = crate::markings::notch_geometry(piece, notch, 0.2) else {
                continue;
            };
            let meta = format!(
                "MUSLIN_NOTCH id={};piece={};segment={};kind={};t={};depth_mm={};label={}",
                notch.id,
                notch.piece,
                notch.segment,
                notch.kind.as_str(),
                fmt_num(notch.t),
                fmt_num(notch.depth_mm),
                notch.label.as_deref().unwrap_or("")
            );
            let label = notch
                .label
                .as_deref()
                .map(dxf_layer_token)
                .unwrap_or_else(|| "-".to_owned());
            let notch_layer = format!(
                "MUSLIN_NOTCH_I{}_P{}_S{}_K{}_T{}_D{}_L{}",
                dxf_layer_token(&notch.id),
                dxf_layer_token(&notch.piece),
                dxf_layer_token(&notch.segment),
                dxf_layer_token(notch.kind.as_str()),
                fmt_num(notch.t),
                fmt_num(notch.depth_mm),
                label
            );
            for (a, b) in geometry.lines {
                push_line(&mut dxf, &notch_layer, a, b);
                push_pair(&mut dxf, 1000, &meta);
            }
        }
    }
    for pleat in &pattern.pleats {
        push_line(&mut dxf, "MUSLIN_PLEAT", pleat.start, pleat.end);
    }
    for annotation in &pattern.annotations {
        let name = if annotation.name.trim().is_empty() {
            annotation.id.as_str()
        } else {
            annotation.name.as_str()
        };
        let layer = format!("MUSLIN_ANNOTATION_{}", dxf_layer_token(name));
        push_pair(&mut dxf, 0, "TEXT");
        push_pair(&mut dxf, 8, &layer);
        push_pair(&mut dxf, 10, &fmt_num(annotation.position_mm.x));
        push_pair(&mut dxf, 20, &fmt_num(annotation.position_mm.y));
        push_pair(&mut dxf, 40, "3.5");
        push_pair(&mut dxf, 1, &annotation.text);
    }
    push_pair(&mut dxf, 0, "ENDSEC");
    push_pair(&mut dxf, 0, "EOF");
    dxf
}

/// Write a pattern to an `.svg` or `.dxf` file chosen by extension. Returns bytes written.
pub fn write_pattern_file(path: &Path, pattern: &Pattern) -> Result<usize> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    let text = match extension.as_deref() {
        Some("svg") => export_pattern_svg(pattern),
        Some("dxf") => export_pattern_dxf(pattern),
        _ => {
            return Err(MuslinError::InvalidPattern(format!(
                "unsupported pattern export '{}' (expected .svg or .dxf)",
                path.display()
            )));
        }
    };
    fs::write(path, text.as_bytes()).map_err(|err| {
        MuslinError::InvalidPattern(format!(
            "could not write pattern export '{}': {err}",
            path.display()
        ))
    })?;
    Ok(text.len())
}

/// Scale all pattern geometry by `factor` in place (used by metadata import).
pub(crate) fn scale_pattern_geometry(pattern: &mut Pattern, factor: f64) {
    if !factor.is_finite() || (factor - 1.0).abs() < 1e-12 {
        return;
    }
    let scale_point = |point: &mut Vec2| {
        point.x *= factor;
        point.y *= factor;
    };
    let scale_path = |path: &mut BezierPath| {
        scale_point(&mut path.start);
        for segment in &mut path.segments {
            match &mut segment.geometry {
                SegmentGeometry::Line { to } => scale_point(to),
                SegmentGeometry::Cubic { c1, c2, to } => {
                    scale_point(c1);
                    scale_point(c2);
                    scale_point(to);
                }
            }
        }
    };
    for piece in &mut pattern.pieces {
        scale_path(&mut piece.outline);
        for line in &mut piece.internal_lines {
            scale_path(&mut line.path);
            if let Some(dart) = line.dart.as_mut() {
                scale_point(&mut dart.apex);
                scale_point(&mut dart.leg_a);
                scale_point(&mut dart.leg_b);
            }
        }
    }
    for rule in &mut pattern.seam_allowances {
        rule.allow_mm *= factor;
    }
    for notch in &mut pattern.notches {
        notch.depth_mm *= factor;
    }
    for pleat in &mut pattern.pleats {
        scale_point(&mut pleat.start);
        scale_point(&mut pleat.end);
        pleat.width_mm *= factor;
        pleat.depth_mm *= factor;
        // Environment-scale extra pleat fields when they are present.
        if let Ok(mut value) = serde_json::to_value(&*pleat) {
            if let Some(object) = value.as_object_mut() {
                for key in ["spacing_mm", "pitch_mm"] {
                    if let Some(number) = object.get(key).and_then(|value| value.as_f64()) {
                        if number != 0.0 {
                            object.insert(key.to_owned(), json!(number * factor));
                        }
                    }
                }
                if let Ok(updated) = serde_json::from_value::<Pleat>(value) {
                    *pleat = updated;
                }
            }
        }
    }
    for pin in &mut pattern.pins {
        if let crate::pattern::PinTarget::Point { at } = &mut pin.target {
            scale_point(at);
        }
    }
    for tack in &mut pattern.tacks {
        scale_point(&mut tack.at_a);
        match &mut tack.target {
            crate::pattern::TackTarget::Point { at, .. } => scale_point(at),
            crate::pattern::TackTarget::Line { start, end, .. } => {
                scale_point(start);
                scale_point(end);
            }
            crate::pattern::TackTarget::Edge { .. } => {}
        }
    }
    for trim in &mut pattern.trims {
        trim.spacing_mm *= factor;
        trim.size_mm *= factor;
        trim.offset_mm *= factor;
        trim.start_mm *= factor;
    }
    for hole in &mut pattern.buttonholes {
        scale_point(&mut hole.at);
        hole.length_mm *= factor;
    }
}
