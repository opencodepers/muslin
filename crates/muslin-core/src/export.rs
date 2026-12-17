//! Exporters: Wavefront OBJ for cloth meshes and a software SVG preview.
//!
//! The SVG preview is an orthographic projection with flat Lambert shading. It is a headless
//! preview generated from real simulation output, not a screenshot of a GUI.

use crate::error::{MuslinError, Result};
use crate::math::Vec3;
use crate::sim::{SimulationFrame, SimulationResult};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// Options for the software SVG preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviewOptions {
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
}

impl Default for PreviewOptions {
    fn default() -> Self {
        Self {
            width: 1200,
            height: 800,
        }
    }
}

impl PreviewOptions {
    /// Validate preview dimensions.
    pub fn validate(&self) -> Result<()> {
        if !(320..=4096).contains(&self.width) || !(240..=4096).contains(&self.height) {
            return Err(MuslinError::Export(
                "preview width must be 320..=4096 and height must be 240..=4096".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Build a Wavefront OBJ string from a simulation result.
///
/// Positions are in metres, Y is up, vertex normals are area-weighted and smooth, and faces are
/// grouped by piece in counter-clockwise order.
pub fn export_obj_string(result: &SimulationResult) -> Result<String> {
    export_obj_positions_string(result, &result.positions_m, None)
}

fn export_obj_positions_string(
    result: &SimulationResult,
    positions: &[Vec3],
    frame_note: Option<&str>,
) -> Result<String> {
    result.validate()?;
    if positions.len() != result.positions_m.len() {
        return Err(MuslinError::Export(
            "OBJ export position count does not match the result".to_owned(),
        ));
    }
    let vertex_count = positions.len();

    let mut normals = vec![Vec3::zero(); vertex_count];
    for triangle in &result.triangles {
        let a = triangle[0] as usize;
        let b = triangle[1] as usize;
        let c = triangle[2] as usize;
        let normal = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        normals[a] += normal;
        normals[b] += normal;
        normals[c] += normal;
    }
    for normal in &mut normals {
        let unit = normal.normalize_or_zero();
        *normal = if unit.length_sq() > 0.5 {
            unit
        } else {
            Vec3::up()
        };
    }

    let mut out = String::new();
    let _ = writeln!(out, "# Muslin {} cloth mesh", result.muslin_version);
    let _ = writeln!(out, "# pattern: {}", result.pattern_name);
    if let Some(note) = frame_note {
        let _ = writeln!(out, "# frame: {note}");
    }
    let _ = writeln!(out, "# units: metres, Y up");
    let _ = writeln!(out, "# vertices: {vertex_count}");
    let _ = writeln!(out, "# triangles: {}", result.triangles.len());
    let _ = writeln!(out, "o muslin_cloth");
    for point in positions {
        let _ = writeln!(out, "v {:.6} {:.6} {:.6}", point.x, point.y, point.z);
    }
    for normal in &normals {
        let _ = writeln!(out, "vn {:.6} {:.6} {:.6}", normal.x, normal.y, normal.z);
    }
    for piece in &result.pieces {
        let _ = writeln!(out, "g {}", sanitize_obj_name(&piece.id));
        for triangle in &result.triangles[piece.triangle_range[0]..piece.triangle_range[1]] {
            let a = triangle[0] as usize + 1;
            let b = triangle[1] as usize + 1;
            let c = triangle[2] as usize + 1;
            let _ = writeln!(out, "f {a}//{a} {b}//{b} {c}//{c}");
        }
    }
    Ok(out)
}

/// Build an OBJ string for one captured animation frame. `frame_index` indexes
/// [`SimulationResult::frames`]; use [`export_obj_string`] for the final pose.
pub fn export_obj_frame_string(result: &SimulationResult, frame_index: usize) -> Result<String> {
    result.validate()?;
    let frame = result.frames.get(frame_index).ok_or_else(|| {
        MuslinError::Export(format!(
            "frame index {frame_index} is out of range: result has {} captured frames",
            result.frames.len()
        ))
    })?;
    let note = format!(
        "{} time {:.4} s step {}",
        frame_index, frame.simulated_time_s, frame.step
    );
    export_obj_positions_string(result, &frame.positions_m, Some(&note))
}

/// Write one OBJ file per captured frame into `directory`, named `{prefix}_0000.obj` onward.
/// Returns the written paths and byte sizes. Fails when the result has no captured frames.
pub fn write_obj_frames(
    result: &SimulationResult,
    directory: &Path,
    prefix: &str,
) -> Result<Vec<(std::path::PathBuf, usize)>> {
    result.validate()?;
    if result.frames.is_empty() {
        return Err(MuslinError::Export(
            "result has no captured frames; simulate with a positive frame stride first".to_owned(),
        ));
    }
    fs::create_dir_all(directory)?;
    let mut written = Vec::with_capacity(result.frames.len());
    for index in 0..result.frames.len() {
        let obj = export_obj_frame_string(result, index)?;
        let path = directory.join(format!("{prefix}_{index:04}.obj"));
        let bytes = write_text(&path, &obj)?;
        written.push((path, bytes));
    }
    Ok(written)
}

/// Documented JSON animation cache containing mesh topology and every captured frame.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimationCache {
    /// Format marker: always `muslin-animation-cache`.
    pub format: String,
    /// Cache format version, currently 1.
    pub version: u32,
    /// Muslin version that wrote the cache.
    pub muslin_version: String,
    /// Pattern name.
    pub pattern_name: String,
    /// Frame rate implied by the simulation step, in frames per second.
    pub fps: f64,
    /// Simulation delta time in seconds.
    pub dt_s: f64,
    /// Coordinate units: always `metres`.
    pub units: String,
    /// Up axis: always `Y`.
    pub up_axis: String,
    /// Number of particles (vertices).
    pub particle_count: usize,
    /// Triangle vertex indices.
    pub triangles: Vec<[u32; 3]>,
    /// Piece vertex and triangle ranges.
    pub pieces: Vec<crate::sim::ResultPieceRegion>,
    /// Captured frames with positions in metres.
    pub frames: Vec<SimulationFrame>,
}

/// Build the JSON animation cache for a result that has captured frames.
pub fn export_animation_cache(result: &SimulationResult) -> Result<AnimationCache> {
    result.validate()?;
    if result.frames.is_empty() {
        return Err(MuslinError::Export(
            "result has no captured frames; simulate with a positive frame stride first".to_owned(),
        ));
    }
    Ok(AnimationCache {
        format: "muslin-animation-cache".to_owned(),
        version: 1,
        muslin_version: result.muslin_version.clone(),
        pattern_name: result.pattern_name.clone(),
        fps: if result.config.dt_s > 0.0 {
            1.0 / result.config.dt_s
        } else {
            0.0
        },
        dt_s: result.config.dt_s,
        units: "metres".to_owned(),
        up_axis: "Y".to_owned(),
        particle_count: result.positions_m.len(),
        triangles: result.triangles.clone(),
        pieces: result.pieces.clone(),
        frames: result.frames.clone(),
    })
}

/// Build the JSON text of the animation cache.
pub fn export_animation_cache_json(result: &SimulationResult) -> Result<String> {
    let cache = export_animation_cache(result)?;
    serde_json::to_string_pretty(&cache)
        .map_err(|err| MuslinError::Export(format!("cannot serialise animation cache: {err}")))
}

/// Write a JSON animation cache file and return the number of bytes written.
pub fn write_animation_cache(result: &SimulationResult, path: &Path) -> Result<usize> {
    let text = export_animation_cache_json(result)?;
    write_text(path, &text)
}

/// Write an OBJ file and return the number of bytes written.
pub fn write_obj(result: &SimulationResult, path: &Path) -> Result<usize> {
    let text = export_obj_string(result)?;
    write_text(path, &text)
}

fn sanitize_obj_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_whitespace() || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    if cleaned.is_empty() {
        "piece".to_owned()
    } else {
        cleaned
    }
}

/// Render an orthographic, shaded SVG preview of a simulation result.
pub fn render_preview_svg(result: &SimulationResult, options: &PreviewOptions) -> Result<String> {
    result.validate()?;
    options.validate()?;

    let width = options.width as f64;
    let height = options.height as f64;
    let ui = (width / 1200.0).clamp(0.6, 1.6);

    // Camera: three-quarter view from the front-right-above, orthographic projection.
    let bounds_center = (result.summary.bounds_min_m + result.summary.bounds_max_m) * 0.5;
    let eye_direction = Vec3::new(0.52, 0.42, 0.74).normalize_or_zero();
    let eye = bounds_center + eye_direction * 4.0;
    let forward = (bounds_center - eye).normalize_or_zero();
    let right = forward.cross(Vec3::up()).normalize_or_zero();
    let up = right.cross(forward).normalize_or_zero();
    let light_direction = Vec3::new(0.25, 0.85, 0.45).normalize_or_zero();
    let half_vector = (light_direction + eye_direction).normalize_or_zero();

    let project_flat = |p: Vec3| -> (f64, f64, f64) {
        let rel = p - bounds_center;
        (rel.dot(right), rel.dot(up), (p - eye).dot(forward))
    };

    let mut min_u = f64::INFINITY;
    let mut max_u = f64::NEG_INFINITY;
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    for p in &result.positions_m {
        let (u, v, _) = project_flat(*p);
        min_u = min_u.min(u);
        max_u = max_u.max(u);
        min_v = min_v.min(v);
        max_v = max_v.max(v);
    }
    if !(min_u.is_finite() && max_u.is_finite() && min_v.is_finite() && max_v.is_finite()) {
        return Err(MuslinError::Export(
            "cannot frame preview: positions have no finite bounds".to_owned(),
        ));
    }

    let margin_x = (width * 0.07).clamp(28.0, 110.0);
    let top = (height * 0.13).clamp(70.0, 124.0);
    let bottom = (height * 0.11).clamp(52.0, 100.0);
    let avail_w = (width - 2.0 * margin_x).max(1.0);
    let avail_h = (height - top - bottom).max(1.0);
    let span_u = (max_u - min_u).max(1e-6);
    let span_v = (max_v - min_v).max(1e-6);
    let scale = (avail_w / span_u).min(avail_h / span_v) * 0.94;
    let center_u = (min_u + max_u) * 0.5;
    let center_v = (min_v + max_v) * 0.5;
    let to_screen = |p: Vec3| -> (f64, f64, f64) {
        let (u, v, depth) = project_flat(p);
        (
            margin_x + avail_w * 0.5 + (u - center_u) * scale,
            top + avail_h * 0.5 - (v - center_v) * scale,
            depth,
        )
    };

    let pattern_title = escape_xml(&result.pattern_name);
    let aria_label = format!(
        "Software preview of the Muslin cloth simulation for {}",
        escape_xml(&result.pattern_name)
    );

    // Background studio gradient and scene clip.
    let mut svg = String::new();
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\" role=\"img\" aria-label=\"{}\">",
        options.width, options.height, options.width, options.height, aria_label
    );
    let _ = writeln!(svg, "  <defs>");
    let _ = writeln!(
        svg,
        "    <radialGradient id=\"studio\" cx=\"48%\" cy=\"38%\" r=\"78%\">"
    );
    let _ = writeln!(svg, "      <stop offset=\"0%\" stop-color=\"#1C252E\"/>");
    let _ = writeln!(svg, "      <stop offset=\"55%\" stop-color=\"#11171D\"/>");
    let _ = writeln!(svg, "      <stop offset=\"100%\" stop-color=\"#080A0D\"/>");
    let _ = writeln!(svg, "    </radialGradient>");
    let _ = writeln!(
        svg,
        "    <clipPath id=\"scene-clip\"><rect x=\"0\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\"/></clipPath>",
        top - 18.0,
        width,
        (height - bottom + 16.0 - (top - 18.0)).max(1.0)
    );
    let _ = writeln!(svg, "  </defs>");
    let _ = writeln!(
        svg,
        "  <rect width=\"{}\" height=\"{}\" fill=\"#080A0D\"/>",
        options.width, options.height
    );
    let _ = writeln!(
        svg,
        "  <rect width=\"{}\" height=\"{}\" fill=\"url(#studio)\"/>",
        options.width, options.height
    );

    // Floor grid on the ground plane, clipped to the scene area.
    let _ = writeln!(
        svg,
        "  <g id=\"floor\" clip-path=\"url(#scene-clip)\" fill=\"none\" stroke=\"#25303A\" stroke-width=\"1\" stroke-opacity=\"0.55\">"
    );
    let ground = result.config.ground_y_m;
    let step = 0.1;
    let grid_center_x = (result.summary.bounds_min_m.x + result.summary.bounds_max_m.x) * 0.5;
    let grid_center_z = (result.summary.bounds_min_m.z + result.summary.bounds_max_m.z) * 0.5;
    let span_x = result.summary.bounds_max_m.x - result.summary.bounds_min_m.x;
    let span_z = result.summary.bounds_max_m.z - result.summary.bounds_min_m.z;
    let half_span = 0.55f64.max(span_x.max(span_z) * 0.9);
    let gx0 = ((grid_center_x - half_span) / step).ceil() as i32;
    let gx1 = ((grid_center_x + half_span) / step).floor() as i32;
    let gz0 = ((grid_center_z - half_span) / step).ceil() as i32;
    let gz1 = ((grid_center_z + half_span) / step).floor() as i32;
    if gx1 >= gx0 && gz1 >= gz0 {
        let z_start = gz0 as f64 * step;
        let z_end = gz1 as f64 * step;
        let x_start = gx0 as f64 * step;
        let x_end = gx1 as f64 * step;
        for ix in gx0..=gx1 {
            let x = ix as f64 * step;
            let (x1, y1, _) = to_screen(Vec3::new(x, ground, z_start));
            let (x2, y2, _) = to_screen(Vec3::new(x, ground, z_end));
            let _ = writeln!(
                svg,
                "    <line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\"/>"
            );
        }
        for iz in gz0..=gz1 {
            let z = iz as f64 * step;
            let (x1, y1, _) = to_screen(Vec3::new(x_start, ground, z));
            let (x2, y2, _) = to_screen(Vec3::new(x_end, ground, z));
            let _ = writeln!(
                svg,
                "    <line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\"/>"
            );
        }
    }
    let _ = writeln!(svg, "  </g>");

    // Cloth triangles, painted back to front. Two-sided lighting keeps the folded back faces lit.
    let palette: [(u8, u8, u8); 4] = [
        (216, 197, 168),
        (170, 186, 196),
        (201, 164, 122),
        (157, 173, 160),
    ];
    struct PaintedTriangle {
        index: usize,
        depth: f64,
        points: [(f64, f64); 3],
        fill: String,
    }
    let mut painted = Vec::with_capacity(result.triangles.len());
    for (index, triangle) in result.triangles.iter().enumerate() {
        let a = triangle[0] as usize;
        let b = triangle[1] as usize;
        let c = triangle[2] as usize;
        let pa = result.positions_m[a];
        let pb = result.positions_m[b];
        let pc = result.positions_m[c];
        let cross = (pb - pa).cross(pc - pa);
        if cross.length_sq() <= 1e-20 {
            continue;
        }
        let mut normal = cross.normalize_or_zero();
        if normal.dot(eye_direction) < 0.0 {
            normal = -normal;
        }
        let lambert = normal.dot(light_direction).max(0.0);
        let hemisphere = 0.5 + 0.5 * normal.y;
        let diffuse = 0.27 + 0.62 * lambert + 0.16 * hemisphere;
        let specular = normal.dot(half_vector).max(0.0).powi(24) * 0.10;

        let piece_index = piece_index_for_triangle(result, index);
        let base = palette[piece_index % palette.len()];
        let shade = |channel: u8| -> u8 {
            ((channel as f64 * diffuse + 255.0 * specular).clamp(0.0, 255.0)).round() as u8
        };
        let fill = format!(
            "#{:02x}{:02x}{:02x}",
            shade(base.0),
            shade(base.1),
            shade(base.2)
        );

        let centroid = (pa + pb + pc) * (1.0 / 3.0);
        let depth = (centroid - eye).dot(forward);
        let (ax, ay, _) = to_screen(pa);
        let (bx, by, _) = to_screen(pb);
        let (cx, cy, _) = to_screen(pc);
        painted.push(PaintedTriangle {
            index,
            depth,
            points: [(ax, ay), (bx, by), (cx, cy)],
            fill,
        });
    }
    painted.sort_by(|a, b| {
        b.depth
            .total_cmp(&a.depth)
            .then_with(|| a.index.cmp(&b.index))
    });

    let _ = writeln!(svg, "  <g id=\"cloth\" clip-path=\"url(#scene-clip)\">");
    for triangle in &painted {
        let [(ax, ay), (bx, by), (cx, cy)] = triangle.points;
        let _ = writeln!(
            svg,
            "    <polygon points=\"{ax:.2},{ay:.2} {bx:.2},{by:.2} {cx:.2},{cy:.2}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"0.55\" stroke-linejoin=\"round\"/>",
            triangle.fill, triangle.fill
        );
    }
    let _ = writeln!(svg, "  </g>");

    // Labels.
    let label_left = margin_x;
    let brand_y = top * 0.34;
    let title_y = brand_y + 25.0 * ui;
    let footer_y = height - bottom * 0.42;
    let _ = writeln!(
        svg,
        "  <g id=\"labels\" font-family=\"Inter, 'Helvetica Neue', Helvetica, Arial, sans-serif\">"
    );
    let _ = writeln!(
        svg,
        "    <text x=\"{label_left:.1}\" y=\"{brand_y:.1}\" fill=\"#D6A35C\" font-size=\"{:.1}\" font-weight=\"600\" letter-spacing=\"{:.1}\">MUSLIN</text>",
        12.5 * ui,
        4.2 * ui
    );
    let _ = writeln!(
        svg,
        "    <text x=\"{label_left:.1}\" y=\"{title_y:.1}\" fill=\"#ECE7DF\" font-size=\"{:.1}\" font-weight=\"500\">{pattern_title}</text>",
        21.0 * ui
    );
    let _ = writeln!(
        svg,
        "    <text x=\"{:.1}\" y=\"{brand_y:.1}\" fill=\"#7C8792\" font-size=\"{:.1}\" font-weight=\"500\" letter-spacing=\"{:.1}\" text-anchor=\"end\">SOFTWARE PREVIEW / v{}</text>",
        width - label_left,
        11.0 * ui,
        2.0 * ui,
        result.muslin_version
    );
    let footer_left = format!(
        "{} particles  /  {} triangles  /  {:.2} s simulated  /  {} mm target spacing",
        result.summary.particle_count,
        result.summary.triangle_count,
        result.summary.simulated_time_s,
        format_spacing(result.config.spacing_mm)
    );
    let _ = writeln!(
        svg,
        "    <text x=\"{label_left:.1}\" y=\"{footer_y:.1}\" fill=\"#8E99A3\" font-size=\"{:.1}\">{}</text>",
        11.5 * ui,
        escape_xml(&footer_left)
    );
    let _ = writeln!(
        svg,
        "    <text x=\"{:.1}\" y=\"{footer_y:.1}\" fill=\"#6F7B86\" font-size=\"{:.1}\" letter-spacing=\"{:.1}\" text-anchor=\"end\">HEADLESS RENDER / v{}</text>",
        width - label_left,
        10.5 * ui,
        1.3 * ui,
        result.muslin_version
    );
    let _ = writeln!(svg, "  </g>");
    let _ = writeln!(svg, "</svg>");
    Ok(svg)
}

fn format_spacing(spacing: f64) -> String {
    if (spacing - spacing.round()).abs() < 1e-9 {
        format!("{}", spacing.round() as i64)
    } else {
        format!("{spacing:.1}")
    }
}

fn piece_index_for_triangle(result: &SimulationResult, triangle_index: usize) -> usize {
    for (piece_index, piece) in result.pieces.iter().enumerate() {
        if triangle_index >= piece.triangle_range[0] && triangle_index < piece.triangle_range[1] {
            return piece_index;
        }
    }
    0
}

fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// Write an SVG preview and return the number of bytes written.
pub fn write_preview_svg(
    result: &SimulationResult,
    path: &Path,
    options: &PreviewOptions,
) -> Result<usize> {
    let svg = render_preview_svg(result, options)?;
    write_text(path, &svg)
}

fn write_text(path: &Path, text: &str) -> Result<usize> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, text)?;
    Ok(text.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{simulate, SimConfig};
    use crate::templates::{create_pattern, TemplateKind};

    fn small_drape() -> SimulationResult {
        let pattern = create_pattern(TemplateKind::Drape, None);
        let config = SimConfig {
            steps: 30,
            spacing_mm: 30.0,
            ..SimConfig::default()
        };
        simulate(&pattern, &config).unwrap()
    }

    fn obj_index(token: &str) -> usize {
        token.split("//").next().unwrap().parse::<usize>().unwrap()
    }

    #[test]
    fn obj_has_positions_normals_faces_and_groups() {
        let result = small_drape();
        let obj = export_obj_string(&result).unwrap();
        let vertex_count = obj.lines().filter(|l| l.starts_with("v ")).count();
        let normal_count = obj.lines().filter(|l| l.starts_with("vn ")).count();
        let face_lines: Vec<&str> = obj.lines().filter(|l| l.starts_with("f ")).collect();
        let groups: Vec<&str> = obj.lines().filter(|l| l.starts_with("g ")).collect();

        assert_eq!(vertex_count, result.positions_m.len());
        assert_eq!(normal_count, result.positions_m.len());
        assert_eq!(face_lines.len(), result.triangles.len());
        assert_eq!(groups, vec!["g front", "g back"]);
        assert!(obj.contains("# units: metres, Y up"));
        assert!(obj.contains("o muslin_cloth"));

        for line in &face_lines {
            let parts: Vec<&str> = line.split_whitespace().collect();
            assert_eq!(parts.len(), 4);
            for token in &parts[1..] {
                let index = obj_index(token);
                assert!((1..=vertex_count).contains(&index), "bad index {token}");
                let normal_index = token.split("//").nth(1).unwrap().parse::<usize>().unwrap();
                assert!((1..=normal_count).contains(&normal_index));
            }
        }
        let normal_line = obj.lines().find(|l| l.starts_with("vn ")).unwrap();
        let components: Vec<f64> = normal_line
            .split_whitespace()
            .skip(1)
            .map(|v| v.parse().unwrap())
            .collect();
        let length = (components[0] * components[0]
            + components[1] * components[1]
            + components[2] * components[2])
            .sqrt();
        assert!((length - 1.0).abs() < 2e-3, "normal length {length}");
    }

    #[test]
    fn svg_preview_contains_shaded_polygons_and_labels() {
        let mut result = small_drape();
        result.pattern_name = "A & B <drape>".to_owned();
        result.summary.pattern_name = "A & B <drape>".to_owned();
        let svg = render_preview_svg(
            &result,
            &PreviewOptions {
                width: 640,
                height: 420,
            },
        )
        .unwrap();
        assert!(svg.starts_with("<svg "));
        assert!(svg.trim_end().ends_with("</svg>"));
        assert!(svg.contains("width=\"640\" height=\"420\""));
        assert!(svg.contains("viewBox=\"0 0 640 420\""));
        assert!(svg.contains("id=\"cloth\""));
        assert!(svg.contains("<polygon points=\""));
        assert!(svg.contains("MUSLIN"));
        assert!(svg.contains("A &amp; B &lt;drape&gt;"));
        assert!(svg.contains(&format!("HEADLESS RENDER / v{}", result.muslin_version)));
        assert!(svg.contains("id=\"floor\""));
        assert!(!svg.contains("<script"));
        let polygon_count = svg.matches("<polygon points=").count();
        assert!(polygon_count > 0 && polygon_count <= result.triangles.len());
    }

    #[test]
    fn preview_options_are_validated() {
        let result = small_drape();
        let err = render_preview_svg(
            &result,
            &PreviewOptions {
                width: 100,
                height: 100,
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("preview width"));
    }

    #[test]
    fn files_are_written_with_parent_directories() {
        let dir = std::env::temp_dir().join(format!("muslin-core-export-{}", std::process::id()));
        let result = small_drape();
        let obj_path = dir.join("a").join("mesh.obj");
        let svg_path = dir.join("b").join("preview.svg");
        let obj_bytes = write_obj(&result, &obj_path).unwrap();
        let svg_bytes = write_preview_svg(&result, &svg_path, &PreviewOptions::default()).unwrap();
        assert_eq!(std::fs::read_to_string(&obj_path).unwrap().len(), obj_bytes);
        assert_eq!(std::fs::read_to_string(&svg_path).unwrap().len(), svg_bytes);
        assert!(obj_bytes > 1000 && svg_bytes > 1000);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn frame_obj_and_animation_cache_export_work() {
        use crate::sim::simulate_with_frames;
        let pattern = create_pattern(TemplateKind::Panel, None);
        let config = SimConfig {
            steps: 6,
            spacing_mm: 50.0,
            ..SimConfig::default()
        };
        let result = simulate_with_frames(&pattern, &config, 2, |_| {}).unwrap();
        assert_eq!(result.frames.len(), 4);
        let frame0 = export_obj_frame_string(&result, 0).unwrap();
        let frame_last = export_obj_frame_string(&result, result.frames.len() - 1).unwrap();
        assert!(frame0.contains("# frame: 0 "));
        assert!(frame0 != frame_last);
        assert!(export_obj_frame_string(&result, 99).is_err());

        let cache_json = export_animation_cache_json(&result).unwrap();
        let cache: AnimationCache = serde_json::from_str(&cache_json).unwrap();
        assert_eq!(cache.format, "muslin-animation-cache");
        assert_eq!(cache.version, 1);
        assert_eq!(cache.units, "metres");
        assert_eq!(cache.up_axis, "Y");
        assert_eq!(cache.particle_count, result.positions_m.len());
        assert_eq!(cache.frames.len(), result.frames.len());
        assert_eq!(cache.triangles.len(), result.triangles.len());
        assert_eq!(cache.fps, 1.0 / config.dt_s);

        let dir = std::env::temp_dir().join(format!("muslin-core-frames-{}", std::process::id()));
        let written = write_obj_frames(&result, &dir, "cloth").unwrap();
        assert_eq!(written.len(), result.frames.len());
        assert!(dir.join("cloth_0000.obj").exists());
        let cache_path = dir.join("cache.json");
        let bytes = write_animation_cache(&result, &cache_path).unwrap();
        assert_eq!(fs::read_to_string(&cache_path).unwrap().len(), bytes);
        let _ = fs::remove_dir_all(&dir);

        let plain = small_drape();
        assert!(export_animation_cache_json(&plain).is_err());
    }
}
