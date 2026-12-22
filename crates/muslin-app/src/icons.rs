//! GitHub Primer Octicons rendered from the real `@primer/octicons` 19.44.0 SVG paths.
//!
//! The SVG files in `assets/octicons/` are unmodified files from `@primer/octicons` (MIT).
//! Each icon is filled (not stroked): we flatten its path data, rasterise it once per
//! context with an even-odd scanline coverage rasteriser (4x4 supersampling) and cache the
//! resulting white-alpha texture. The painter tints that texture with the active Primer
//! foreground role, so icons stay crisp in light and dark mode without glyphs or emoji.

use eframe::egui::{Color32, ColorImage, Painter, Pos2, Rect, TextureHandle, TextureOptions};
use std::cell::RefCell;
use std::collections::HashMap;

/// (UI alias, real octicon file stem, unmodified SVG source).
const ICON_FILES: &[(&str, &str, &str)] = &[
    (
        "box",
        "package-16",
        include_str!("../assets/octicons/package-16.svg"),
    ),
    (
        "check",
        "check-16",
        include_str!("../assets/octicons/check-16.svg"),
    ),
    (
        "chevron-down",
        "chevron-down-16",
        include_str!("../assets/octicons/chevron-down-16.svg"),
    ),
    (
        "circle-dot",
        "dot-fill-16",
        include_str!("../assets/octicons/dot-fill-16.svg"),
    ),
    (
        "download",
        "download-16",
        include_str!("../assets/octicons/download-16.svg"),
    ),
    (
        "eye",
        "eye-16",
        include_str!("../assets/octicons/eye-16.svg"),
    ),
    (
        "eye-off",
        "eye-closed-16",
        include_str!("../assets/octicons/eye-closed-16.svg"),
    ),
    (
        "file-plus",
        "file-added-16",
        include_str!("../assets/octicons/file-added-16.svg"),
    ),
    (
        "folder-open",
        "file-directory-open-fill-16",
        include_str!("../assets/octicons/file-directory-open-fill-16.svg"),
    ),
    (
        "hand",
        "arrow-both-16",
        include_str!("../assets/octicons/arrow-both-16.svg"),
    ),
    (
        "info",
        "info-16",
        include_str!("../assets/octicons/info-16.svg"),
    ),
    (
        "layers",
        "stack-16",
        include_str!("../assets/octicons/stack-16.svg"),
    ),
    (
        "library",
        "book-16",
        include_str!("../assets/octicons/book-16.svg"),
    ),
    (
        "magnet",
        "table-16",
        include_str!("../assets/octicons/table-16.svg"),
    ),
    (
        "maximize-2",
        "screen-full-16",
        include_str!("../assets/octicons/screen-full-16.svg"),
    ),
    (
        "minus",
        "dash-16",
        include_str!("../assets/octicons/dash-16.svg"),
    ),
    (
        "mouse-pointer-2",
        "cursor-16",
        include_str!("../assets/octicons/cursor-16.svg"),
    ),
    (
        "move",
        "arrow-switch-16",
        include_str!("../assets/octicons/arrow-switch-16.svg"),
    ),
    (
        "pause",
        "pause-16",
        include_str!("../assets/octicons/pause-16.svg"),
    ),
    (
        "pen-line",
        "pencil-16",
        include_str!("../assets/octicons/pencil-16.svg"),
    ),
    (
        "pin",
        "pin-16",
        include_str!("../assets/octicons/pin-16.svg"),
    ),
    (
        "play",
        "play-16",
        include_str!("../assets/octicons/play-16.svg"),
    ),
    (
        "plus",
        "plus-16",
        include_str!("../assets/octicons/plus-16.svg"),
    ),
    (
        "redo-2",
        "redo-16",
        include_str!("../assets/octicons/redo-16.svg"),
    ),
    (
        "rotate-3d",
        "sync-16",
        include_str!("../assets/octicons/sync-16.svg"),
    ),
    (
        "rotate-ccw",
        "sync-16",
        include_str!("../assets/octicons/sync-16.svg"),
    ),
    (
        "ruler",
        "triangle-16",
        include_str!("../assets/octicons/triangle-16.svg"),
    ),
    (
        "save",
        "file-check-16",
        include_str!("../assets/octicons/file-check-16.svg"),
    ),
    (
        "scissors",
        "git-merge-16",
        include_str!("../assets/octicons/git-merge-16.svg"),
    ),
    (
        "settings",
        "gear-16",
        include_str!("../assets/octicons/gear-16.svg"),
    ),
    (
        "skip-back",
        "chevron-left-16",
        include_str!("../assets/octicons/chevron-left-16.svg"),
    ),
    (
        "skip-forward",
        "chevron-right-16",
        include_str!("../assets/octicons/chevron-right-16.svg"),
    ),
    (
        "sparkles",
        "sparkles-fill-16",
        include_str!("../assets/octicons/sparkles-fill-16.svg"),
    ),
    (
        "spline",
        "graph-16",
        include_str!("../assets/octicons/graph-16.svg"),
    ),
    (
        "triangle-alert",
        "alert-16",
        include_str!("../assets/octicons/alert-16.svg"),
    ),
    (
        "trash-2",
        "trash-16",
        include_str!("../assets/octicons/trash-16.svg"),
    ),
    (
        "undo-2",
        "undo-16",
        include_str!("../assets/octicons/undo-16.svg"),
    ),
    ("x", "x-16", include_str!("../assets/octicons/x-16.svg")),
    (
        "zoom-in",
        "zoom-in-16",
        include_str!("../assets/octicons/zoom-in-16.svg"),
    ),
    (
        "zoom-out",
        "zoom-out-16",
        include_str!("../assets/octicons/zoom-out-16.svg"),
    ),
    (
        "search",
        "search-16",
        include_str!("../assets/octicons/search-16.svg"),
    ),
    (
        "upload",
        "upload-16",
        include_str!("../assets/octicons/upload-16.svg"),
    ),
    (
        "media",
        "file-media-16",
        include_str!("../assets/octicons/file-media-16.svg"),
    ),
    (
        "clock",
        "clock-16",
        include_str!("../assets/octicons/clock-16.svg"),
    ),
];

thread_local! {
    static ICON_CACHE: RefCell<HashMap<(usize, &'static str), TextureHandle>> =
        RefCell::new(HashMap::new());
}

/// Draw a real Octicon centred in `rect`, tinted with `color`. `stroke_px` is kept for
/// call-site compatibility and is ignored because Octicons are filled shapes.
pub fn draw_icon(painter: &Painter, rect: Rect, name: &str, color: Color32, _stroke_px: f32) {
    let Some((_, octicon, svg)) = ICON_FILES.iter().find(|(alias, _, _)| *alias == name) else {
        return;
    };
    let size = rect.width().min(rect.height());
    if size <= 1.0 {
        return;
    }
    let ctx = painter.ctx();
    let key = (ctx as *const _ as usize, *octicon);
    let texture_id = ICON_CACHE.with(|cache| {
        if let Some(handle) = cache.borrow().get(&key) {
            return Some(handle.id());
        }
        let image = rasterize(svg, 64);
        let handle = ctx.load_texture(format!("octicon-{octicon}"), image, TextureOptions::LINEAR);
        let id = handle.id();
        cache.borrow_mut().insert(key, handle);
        Some(id)
    });
    let Some(texture_id) = texture_id else {
        return;
    };
    painter.image(
        texture_id,
        rect,
        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
        color,
    );
}

/// Rasterise an octicon SVG into a white, premultiplied-alpha image with even-odd fill.
fn rasterize(svg: &str, px: usize) -> ColorImage {
    let subpaths = parse_svg(svg);
    let scale = px as f32 / 16.0;
    let ss: usize = 4;
    let w = px * ss;
    let mut coverage = vec![0.0_f32; px * px];
    let mut row = vec![0.0_f32; w];
    for sy in 0..w {
        let y = (sy as f32 + 0.5) / (ss as f32 * scale);
        row.fill(0.0);
        let mut xs: Vec<f32> = Vec::new();
        for path in &subpaths {
            if path.len() < 2 {
                continue;
            }
            let n = path.len();
            for i in 0..n {
                let a = path[i];
                let b = path[(i + 1) % n];
                if (a.1 <= y) != (b.1 <= y) {
                    let t = (y - a.1) / (b.1 - a.1);
                    xs.push(a.0 + t * (b.0 - a.0));
                }
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mut i = 0;
        while i + 1 < xs.len() {
            let x0 = xs[i] * scale * ss as f32;
            let x1 = xs[i + 1] * scale * ss as f32;
            let c0 = x0.floor().max(0.0) as usize;
            let c1 = (x1.ceil().max(0.0) as usize).min(w);
            for cell in row.iter_mut().take(c1).skip(c0) {
                *cell += 1.0;
            }
            i += 2;
        }
        let py = sy / ss;
        for px_i in 0..px {
            let mut sum = 0.0;
            for k in 0..ss {
                sum += row[px_i * ss + k];
            }
            coverage[py * px + px_i] += sum;
        }
    }
    let total = (ss * ss) as f32;
    let pixels = coverage
        .into_iter()
        .map(|value| {
            let alpha = ((value / total) * 255.0).round().clamp(0.0, 255.0) as u8;
            Color32::from_white_alpha(alpha)
        })
        .collect();
    ColorImage {
        size: [px, px],
        pixels,
    }
}

fn parse_svg(svg: &str) -> Vec<Vec<(f32, f32)>> {
    let mut out = Vec::new();
    let bytes = svg.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        let Some(rel_end) = svg[i..].find('>') else {
            break;
        };
        let tag = &svg[i + 1..i + rel_end];
        let tag_name = tag
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        match tag_name {
            "path" => {
                if let Some(d) = attr(tag, "d") {
                    out.extend(parse_path(&d));
                }
            }
            "circle" => {
                let cx = attr_num(tag, "cx").unwrap_or(0.0);
                let cy = attr_num(tag, "cy").unwrap_or(0.0);
                let r = attr_num(tag, "r").unwrap_or(0.0);
                if r > 0.0 {
                    let mut pts = Vec::new();
                    for step in 0..=32 {
                        let a = std::f32::consts::TAU * step as f32 / 32.0;
                        pts.push((cx + r * a.cos(), cy + r * a.sin()));
                    }
                    out.push(pts);
                }
            }
            "line" => {
                let x1 = attr_num(tag, "x1").unwrap_or(0.0);
                let y1 = attr_num(tag, "y1").unwrap_or(0.0);
                let x2 = attr_num(tag, "x2").unwrap_or(0.0);
                let y2 = attr_num(tag, "y2").unwrap_or(0.0);
                out.push(vec![(x1, y1), (x2, y2)]);
            }
            "rect" => {
                let x = attr_num(tag, "x").unwrap_or(0.0);
                let y = attr_num(tag, "y").unwrap_or(0.0);
                let w = attr_num(tag, "width").unwrap_or(0.0);
                let h = attr_num(tag, "height").unwrap_or(0.0);
                let r = attr_num(tag, "rx").unwrap_or(0.0).min(w * 0.5).min(h * 0.5);
                if w > 0.0 && h > 0.0 {
                    let mut pts = Vec::new();
                    let corners = [
                        (x + w - r, y + r, -std::f32::consts::FRAC_PI_2),
                        (x + w - r, y + h - r, 0.0),
                        (x + r, y + h - r, std::f32::consts::FRAC_PI_2),
                        (x + r, y + r, std::f32::consts::PI),
                    ];
                    for (cx, cy, start) in corners {
                        for step in 0..=6 {
                            let a = start + std::f32::consts::FRAC_PI_2 * step as f32 / 6.0;
                            pts.push((cx + r * a.cos(), cy + r * a.sin()));
                        }
                    }
                    pts.push(pts[0]);
                    out.push(pts);
                }
            }
            "polyline" | "polygon" => {
                if let Some(points) = attr(tag, "points") {
                    let nums = numbers(&points);
                    let mut pts: Vec<(f32, f32)> = nums
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|pair| (pair[0], pair[1]))
                        .collect();
                    if tag_name == "polygon" && pts.len() > 2 {
                        pts.push(pts[0]);
                    }
                    if pts.len() >= 2 {
                        out.push(pts);
                    }
                }
            }
            _ => {}
        }
        i += rel_end + 1;
    }
    out
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

fn attr_num(tag: &str, name: &str) -> Option<f32> {
    attr(tag, name)?.trim().parse::<f32>().ok()
}

fn numbers(text: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_digit() || c == '-' || c == '+' || c == '.' {
            let start = i;
            if c == '-' || c == '+' {
                i += 1;
            }
            let mut seen_dot = false;
            while i < chars.len() {
                let ch = chars[i];
                if ch.is_ascii_digit() {
                    i += 1;
                } else if ch == '.' && !seen_dot {
                    seen_dot = true;
                    i += 1;
                } else {
                    break;
                }
            }
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                let exp_start = i;
                i += 1;
                if i < chars.len() && (chars[i] == '-' || chars[i] == '+') {
                    i += 1;
                }
                let digits_start = i;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                if i == digits_start {
                    i = exp_start;
                }
            }
            let token: String = chars[start..i].iter().collect();
            if let Ok(value) = token.parse::<f32>() {
                out.push(value);
            }
        } else {
            i += 1;
        }
    }
    out
}

fn parse_path(d: &str) -> Vec<Vec<(f32, f32)>> {
    let mut polylines: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut current: Vec<(f32, f32)> = Vec::new();
    let mut cx = 0.0f32;
    let mut cy = 0.0f32;
    let mut sx = 0.0f32;
    let mut sy = 0.0f32;
    let mut last_ctrl: Option<(f32, f32)> = None;
    let mut last_cmd = ' ';
    let chars: Vec<char> = d.chars().collect();
    let mut i = 0usize;

    let skip_sep = |i: &mut usize, chars: &[char]| {
        while *i < chars.len() && (chars[*i].is_whitespace() || chars[*i] == ',') {
            *i += 1;
        }
    };
    let read_num = |i: &mut usize, chars: &[char]| -> Option<f32> {
        skip_sep(i, chars);
        if *i >= chars.len() {
            return None;
        }
        let start = *i;
        if chars[*i] == '-' || chars[*i] == '+' {
            *i += 1;
        }
        let mut seen_dot = false;
        while *i < chars.len() {
            let ch = chars[*i];
            if ch.is_ascii_digit() {
                *i += 1;
            } else if ch == '.' && !seen_dot {
                seen_dot = true;
                *i += 1;
            } else {
                break;
            }
        }
        if *i < chars.len() && (chars[*i] == 'e' || chars[*i] == 'E') {
            let exp_start = *i;
            *i += 1;
            if *i < chars.len() && (chars[*i] == '-' || chars[*i] == '+') {
                *i += 1;
            }
            let digits_start = *i;
            while *i < chars.len() && chars[*i].is_ascii_digit() {
                *i += 1;
            }
            if *i == digits_start {
                *i = exp_start;
            }
        }
        let token: String = chars[start..*i].iter().collect();
        token.parse::<f32>().ok()
    };

    while i < chars.len() {
        skip_sep(&mut i, &chars);
        if i >= chars.len() {
            break;
        }
        let ch = chars[i];
        let cmd = if ch.is_ascii_alphabetic() {
            i += 1;
            ch
        } else {
            // Implicit repeat of the previous command; after M/m it becomes L/l.
            match last_cmd {
                'M' => 'L',
                'm' => 'l',
                other => other,
            }
        };
        let rel = cmd.is_ascii_lowercase();
        let upper = cmd.to_ascii_uppercase();
        let ox = if rel { cx } else { 0.0 };
        let oy = if rel { cy } else { 0.0 };
        match upper {
            'M' => {
                let Some(x) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(y) = read_num(&mut i, &chars) else {
                    break;
                };
                if current.len() >= 2 {
                    polylines.push(std::mem::take(&mut current));
                }
                cx = x + ox;
                cy = y + oy;
                sx = cx;
                sy = cy;
                current.push((cx, cy));
                last_ctrl = None;
            }
            'L' => {
                let Some(x) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(y) = read_num(&mut i, &chars) else {
                    break;
                };
                cx = x + ox;
                cy = y + oy;
                current.push((cx, cy));
                last_ctrl = None;
            }
            'H' => {
                let Some(x) = read_num(&mut i, &chars) else {
                    break;
                };
                cx = x + ox;
                current.push((cx, cy));
                last_ctrl = None;
            }
            'V' => {
                let Some(y) = read_num(&mut i, &chars) else {
                    break;
                };
                cy = y + oy;
                current.push((cx, cy));
                last_ctrl = None;
            }
            'C' => {
                let Some(x1) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(y1) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(x2) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(y2) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(x) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(y) = read_num(&mut i, &chars) else {
                    break;
                };
                let p0 = (cx, cy);
                let p1 = (x1 + ox, y1 + oy);
                let p2 = (x2 + ox, y2 + oy);
                let p3 = (x + ox, y + oy);
                for step in 1..=16 {
                    let t = step as f32 / 16.0;
                    current.push(cubic(p0, p1, p2, p3, t));
                }
                last_ctrl = Some(p2);
                cx = p3.0;
                cy = p3.1;
            }
            'S' => {
                let Some(x2) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(y2) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(x) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(y) = read_num(&mut i, &chars) else {
                    break;
                };
                let p0 = (cx, cy);
                let p1 = match last_ctrl {
                    Some((lx, ly)) if matches!(last_cmd.to_ascii_uppercase(), 'C' | 'S') => {
                        (2.0 * cx - lx, 2.0 * cy - ly)
                    }
                    _ => p0,
                };
                let p2 = (x2 + ox, y2 + oy);
                let p3 = (x + ox, y + oy);
                for step in 1..=16 {
                    let t = step as f32 / 16.0;
                    current.push(cubic(p0, p1, p2, p3, t));
                }
                last_ctrl = Some(p2);
                cx = p3.0;
                cy = p3.1;
            }
            'Q' => {
                let Some(x1) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(y1) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(x) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(y) = read_num(&mut i, &chars) else {
                    break;
                };
                let p0 = (cx, cy);
                let p1 = (x1 + ox, y1 + oy);
                let p2 = (x + ox, y + oy);
                for step in 1..=12 {
                    let t = step as f32 / 12.0;
                    let mt = 1.0 - t;
                    current.push((
                        mt * mt * p0.0 + 2.0 * mt * t * p1.0 + t * t * p2.0,
                        mt * mt * p0.1 + 2.0 * mt * t * p1.1 + t * t * p2.1,
                    ));
                }
                last_ctrl = Some(p1);
                cx = p2.0;
                cy = p2.1;
            }
            'T' => {
                let Some(x) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(y) = read_num(&mut i, &chars) else {
                    break;
                };
                let p0 = (cx, cy);
                let p1 = match last_ctrl {
                    Some((lx, ly)) if matches!(last_cmd.to_ascii_uppercase(), 'Q' | 'T') => {
                        (2.0 * cx - lx, 2.0 * cy - ly)
                    }
                    _ => p0,
                };
                let p2 = (x + ox, y + oy);
                for step in 1..=12 {
                    let t = step as f32 / 12.0;
                    let mt = 1.0 - t;
                    current.push((
                        mt * mt * p0.0 + 2.0 * mt * t * p1.0 + t * t * p2.0,
                        mt * mt * p0.1 + 2.0 * mt * t * p1.1 + t * t * p2.1,
                    ));
                }
                last_ctrl = Some(p1);
                cx = p2.0;
                cy = p2.1;
            }
            'A' => {
                let Some(rx) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(ry) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(rot) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(large) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(sweep) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(x) = read_num(&mut i, &chars) else {
                    break;
                };
                let Some(y) = read_num(&mut i, &chars) else {
                    break;
                };
                let end = (x + ox, y + oy);
                let pts = arc_points(
                    (cx, cy),
                    (rx.abs(), ry.abs()),
                    rot,
                    large != 0.0,
                    sweep != 0.0,
                    end,
                );
                current.extend(pts);
                cx = end.0;
                cy = end.1;
                last_ctrl = None;
            }
            'Z' => {
                cx = sx;
                cy = sy;
                current.push((sx, sy));
                if current.len() >= 2 {
                    polylines.push(std::mem::take(&mut current));
                }
                last_ctrl = None;
            }
            _ => break,
        }
        last_cmd = cmd;
    }
    if current.len() >= 2 {
        polylines.push(current);
    }
    polylines
}

fn cubic(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), t: f32) -> (f32, f32) {
    let mt = 1.0 - t;
    let a = mt * mt * mt;
    let b = 3.0 * mt * mt * t;
    let c = 3.0 * mt * t * t;
    let d = t * t * t;
    (
        a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
        a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
    )
}

#[allow(clippy::too_many_arguments)]
fn arc_points(
    start: (f32, f32),
    radii: (f32, f32),
    rotation_deg: f32,
    large_arc: bool,
    sweep: bool,
    end: (f32, f32),
) -> Vec<(f32, f32)> {
    let (mut rx, mut ry) = radii;
    if rx <= 1e-6 || ry <= 1e-6 || (start.0 - end.0).abs() < 1e-6 && (start.1 - end.1).abs() < 1e-6
    {
        return vec![end];
    }
    let phi = rotation_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let dx = (start.0 - end.0) * 0.5;
    let dy = (start.1 - end.1) * 0.5;
    let x1p = cos_phi * dx + sin_phi * dy;
    let y1p = -sin_phi * dx + cos_phi * dy;
    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let scale = lambda.sqrt();
        rx *= scale;
        ry *= scale;
    }
    let num = (rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p).max(0.0);
    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    let factor = if den > 1e-12 {
        (num / den).sqrt() * if large_arc == sweep { -1.0 } else { 1.0 }
    } else {
        0.0
    };
    let cxp = factor * (rx * y1p / ry);
    let cyp = factor * (-ry * x1p / rx);
    let cx = cos_phi * cxp - sin_phi * cyp + (start.0 + end.0) * 0.5;
    let cy = sin_phi * cxp + cos_phi * cyp + (start.1 + end.1) * 0.5;
    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| -> f32 {
        let dot = ux * vx + uy * vy;
        let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt();
        let mut a = (dot / len.max(1e-12)).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 {
            a = -a;
        }
        a
    };
    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;
    let theta1 = angle(1.0, 0.0, ux, uy);
    let mut delta = angle(ux, uy, vx, vy);
    if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    }
    let steps = ((delta.abs() / (std::f32::consts::PI / 12.0)).ceil() as usize).max(4);
    let mut pts = Vec::with_capacity(steps);
    for step in 1..=steps {
        let t = theta1 + delta * step as f32 / steps as f32;
        let (sin_t, cos_t) = t.sin_cos();
        let x = cx + cos_phi * rx * cos_t - sin_phi * ry * sin_t;
        let y = cy + sin_phi * rx * cos_t + cos_phi * ry * sin_t;
        pts.push((x, y));
    }
    pts
}
