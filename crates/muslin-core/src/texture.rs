//! Fabric-paint textures baked from a UV layout.
//!
//! The painter rasterises the triangle UVs into a square image, fills the covered texels with a
//! deterministic procedural fabric pattern (plain, stripes, checks, or denim twill), and encodes
//! the result as an 8-bit RGB PNG. No random number generator, GPU, or external image crate is
//! used. Textures can be written beside textured retopology OBJ/MTL exports and are embedded in
//! the texture-aware glTF/GLB exporters.

use crate::error::{MuslinError, Result};
use crate::math::{Vec2, Vec3};
use crate::retopo::RetopoMesh;
use crate::sim::SimulationResult;
use crate::uv::{compute_uv_layout, UvLayout, UvMethod};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::str::FromStr;

/// Procedural fabric paint pattern.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FabricPattern {
    /// Solid base colour with a subtle weave.
    #[default]
    Plain,
    /// Vertical accent stripes along U.
    Stripes,
    /// Two-direction gingham checks.
    Checks,
    /// Diagonal denim twill with warp-thread variation.
    DenimTwill,
}

impl FabricPattern {
    /// Parse a pattern name.
    pub fn parse(value: &str) -> Result<Self> {
        value
            .trim()
            .to_ascii_lowercase()
            .replace([' ', '-'], "_")
            .parse()
    }

    /// Human-readable label.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Plain => "Plain",
            Self::Stripes => "Stripes",
            Self::Checks => "Checks",
            Self::DenimTwill => "Denim twill",
        }
    }
}

impl fmt::Display for FabricPattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Plain => "plain",
            Self::Stripes => "stripes",
            Self::Checks => "checks",
            Self::DenimTwill => "denim_twill",
        })
    }
}

impl FromStr for FabricPattern {
    type Err = MuslinError;
    fn from_str(value: &str) -> Result<Self> {
        match value
            .trim()
            .to_ascii_lowercase()
            .replace([' ', '-'], "_")
            .as_str()
        {
            "plain" | "solid" => Ok(Self::Plain),
            "stripes" | "stripe" | "striped" => Ok(Self::Stripes),
            "checks" | "check" | "checkered" | "gingham" => Ok(Self::Checks),
            "denim_twill" | "denim" | "twill" => Ok(Self::DenimTwill),
            other => Err(MuslinError::Export(format!(
                "unknown fabric pattern '{other}' (expected plain, stripes, checks, or denim_twill)"
            ))),
        }
    }
}

/// Paint parameters for a baked fabric texture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FabricPaint {
    /// Pattern to paint inside UV islands.
    pub pattern: FabricPattern,
    /// Base fabric colour (sRGB 8-bit).
    pub base_color: [u8; 3],
    /// Accent colour used by stripes, checks, and twill.
    pub accent_color: [u8; 3],
    /// Accent band width, in UV units (1.0 spans the whole atlas).
    pub stripe_width: f64,
    /// Pattern period, in UV units.
    pub stripe_spacing: f64,
    /// Square texture size in pixels.
    pub size: u32,
}

impl Default for FabricPaint {
    fn default() -> Self {
        Self {
            pattern: FabricPattern::Plain,
            base_color: [86, 112, 148],
            accent_color: [232, 226, 212],
            stripe_width: 0.30,
            stripe_spacing: 0.60,
            size: 1024,
        }
    }
}

impl FabricPaint {
    /// Validate paint parameters.
    pub fn validate(&self) -> Result<()> {
        if !(64..=4096).contains(&self.size) {
            return Err(MuslinError::Export(
                "texture size must be in [64, 4096] pixels".to_owned(),
            ));
        }
        if !self.stripe_spacing.is_finite() || self.stripe_spacing <= 0.0 {
            return Err(MuslinError::Export(
                "texture stripe_spacing must be a positive finite number".to_owned(),
            ));
        }
        if !self.stripe_width.is_finite() || self.stripe_width < 0.0 {
            return Err(MuslinError::Export(
                "texture stripe_width must be a non-negative finite number".to_owned(),
            ));
        }
        Ok(())
    }
}

/// A baked texture image plus its encoded PNG bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct BakedTexture {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Pattern that was painted.
    pub pattern: FabricPattern,
    /// Base colour used.
    pub base_color: [u8; 3],
    /// Accent colour used.
    pub accent_color: [u8; 3],
    /// RGBA pixels, row-major from top-left, length `width * height * 4`.
    pub pixels: Vec<u8>,
    /// Encoded 8-bit RGB PNG bytes.
    pub png_rgb: Vec<u8>,
    /// Fraction of texels covered by UV islands, in [0, 1].
    pub covered_fraction: f64,
}

fn hash2(x: u32, y: u32) -> f64 {
    let mut v = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA6B);
    v ^= v >> 15;
    v = v.wrapping_mul(0x2C1B_3C6D);
    v ^= v >> 12;
    v = v.wrapping_mul(0x297A_2D39);
    v ^= v >> 15;
    (v & 0xFFFF) as f64 / 65535.0
}

fn mix(a: [u8; 3], b: [u8; 3], t: f64) -> [f64; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] as f64 * (1.0 - t) + b[0] as f64 * t,
        a[1] as f64 * (1.0 - t) + b[1] as f64 * t,
        a[2] as f64 * (1.0 - t) + b[2] as f64 * t,
    ]
}

fn paint_texel(paint: &FabricPaint, x: u32, y: u32, width: u32, height: u32) -> [u8; 3] {
    let fx = x as f64 / width as f64;
    let fy = y as f64 / height as f64;
    let spacing = paint.stripe_spacing.max(1e-6);
    let duty = (paint.stripe_width / spacing).clamp(0.0, 1.0);
    let noise = (hash2(x, y) - 0.5) * 0.05;
    let base = paint.base_color;
    let accent = paint.accent_color;
    let rgb = match paint.pattern {
        FabricPattern::Plain => {
            let weave = (((x / 2 + y / 2) % 2) as f64 - 0.5) * 0.025;
            mix(base, base, 0.0).map(|c| c * (1.0 + weave + noise))
        }
        FabricPattern::Stripes => {
            let phase = (fx / spacing).fract();
            let t = if phase < duty { 0.88 } else { 0.0 };
            mix(base, accent, t).map(|c| c * (1.0 + noise))
        }
        FabricPattern::Checks => {
            let in_u = (fx / spacing).fract() < duty;
            let in_v = (fy / spacing).fract() < duty;
            let t = match (in_u, in_v) {
                (true, true) => 0.9,
                (true, false) | (false, true) => 0.35,
                (false, false) => 0.0,
            };
            mix(base, accent, t).map(|c| c * (1.0 + noise))
        }
        FabricPattern::DenimTwill => {
            // 2/1 twill: diagonal ribs at roughly 63 degrees with a warp/weft ripple.
            let diag = (fx + 2.0 * fy) / (spacing * 0.5).max(1e-6);
            let phase = diag.fract();
            let rib = if phase < duty * 0.75 { 1.0 } else { 0.0 };
            let warp = ((x as f64 / 3.0).sin() * 0.5 + 0.5) * 0.06;
            let t = 0.18 + rib * 0.34;
            mix(base, accent, t).map(|c| c * (1.0 + warp + noise + rib * 0.04))
        }
    };
    [
        rgb[0].round().clamp(0.0, 255.0) as u8,
        rgb[1].round().clamp(0.0, 255.0) as u8,
        rgb[2].round().clamp(0.0, 255.0) as u8,
    ]
}

/// Bake a fabric texture from the UV layout of a simulation result.
pub fn bake_fabric_texture(
    result: &SimulationResult,
    layout: &UvLayout,
    paint: &FabricPaint,
) -> Result<BakedTexture> {
    result.validate()?;
    paint.validate()?;
    if layout.uvs.len() != result.positions_m.len() {
        return Err(MuslinError::Export(
            "cannot bake texture: layout UV count does not match vertex count".to_owned(),
        ));
    }
    let size = paint.size;
    let side = size as usize;
    let mut mask = vec![false; side * side];
    for triangle in &result.triangles {
        let ia = triangle[0] as usize;
        let ib = triangle[1] as usize;
        let ic = triangle[2] as usize;
        if ia >= layout.uvs.len() || ib >= layout.uvs.len() || ic >= layout.uvs.len() {
            continue;
        }
        let a = Vec2::new(layout.uvs[ia][0], layout.uvs[ia][1]);
        let b = Vec2::new(layout.uvs[ib][0], layout.uvs[ib][1]);
        let c = Vec2::new(layout.uvs[ic][0], layout.uvs[ic][1]);
        let denom = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
        if denom.abs() <= 1e-18 {
            continue;
        }
        let min_x = a.x.min(b.x).min(c.x).clamp(0.0, 1.0);
        let max_x = a.x.max(b.x).max(c.x).clamp(0.0, 1.0);
        let min_y = a.y.min(b.y).min(c.y).clamp(0.0, 1.0);
        let max_y = a.y.max(b.y).max(c.y).clamp(0.0, 1.0);
        let x0 = ((min_x * size as f64).floor() as i64).max(0) as usize;
        let x1 = ((max_x * size as f64).ceil() as i64)
            .min(size as i64 - 1)
            .max(0) as usize;
        let y0 = ((min_y * size as f64).floor() as i64).max(0) as usize;
        let y1 = ((max_y * size as f64).ceil() as i64)
            .min(size as i64 - 1)
            .max(0) as usize;
        if x0 > x1 || y0 > y1 {
            continue;
        }
        for py in y0..=y1 {
            let v = (py as f64 + 0.5) / size as f64;
            for px in x0..=x1 {
                let u = (px as f64 + 0.5) / size as f64;
                let wa = ((b.y - c.y) * (u - c.x) + (c.x - b.x) * (v - c.y)) / denom;
                let wb = ((c.y - a.y) * (u - c.x) + (a.x - c.x) * (v - c.y)) / denom;
                let wc = 1.0 - wa - wb;
                if wa >= -1e-9 && wb >= -1e-9 && wc >= -1e-9 {
                    mask[py * side + px] = true;
                }
            }
        }
    }
    let mut pixels = vec![0u8; side * side * 4];
    let mut rgb_png = Vec::with_capacity(side * side * 3 + side);
    let outside = [
        (paint.base_color[0] as f64 * 0.22) as u8,
        (paint.base_color[1] as f64 * 0.22) as u8,
        (paint.base_color[2] as f64 * 0.22) as u8,
    ];
    let mut covered = 0usize;
    for y in 0..side {
        rgb_png.push(0); // filter type 0
        for x in 0..side {
            let idx = y * side + x;
            let rgb = if mask[idx] {
                covered += 1;
                paint_texel(paint, x as u32, y as u32, size, size)
            } else {
                outside
            };
            pixels[idx * 4] = rgb[0];
            pixels[idx * 4 + 1] = rgb[1];
            pixels[idx * 4 + 2] = rgb[2];
            pixels[idx * 4 + 3] = 255;
            rgb_png.extend_from_slice(&rgb);
        }
    }
    let png_rgb = encode_png_rgb(size, size, &rgb_png);
    Ok(BakedTexture {
        width: size,
        height: size,
        pattern: paint.pattern,
        base_color: paint.base_color,
        accent_color: paint.accent_color,
        pixels,
        png_rgb,
        covered_fraction: covered as f64 / (side * side) as f64,
    })
}

/// Paint a full-square swatch from a fabric preset's material colours, using the same
/// texel painter as the UV-baked texture. Used by the browser fabric preview.
pub fn solid_fabric_texture(
    kind: crate::fabric::FabricKind,
    pattern: FabricPattern,
    size: u32,
) -> Result<BakedTexture> {
    let size = size.clamp(64, 1024);
    let material = kind.material();
    let to_srgb = |c: f32| -> u8 {
        let c = c as f64;
        let s = if c <= 0.0031308 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (s * 255.0).round().clamp(0.0, 255.0) as u8
    };
    let base_color = [
        to_srgb(material.base_color[0]),
        to_srgb(material.base_color[1]),
        to_srgb(material.base_color[2]),
    ];
    let accent_color = [
        to_srgb(material.sheen_color[0]),
        to_srgb(material.sheen_color[1]),
        to_srgb(material.sheen_color[2]),
    ];
    let paint = FabricPaint {
        pattern,
        base_color,
        accent_color,
        stripe_width: 0.30,
        stripe_spacing: 0.60,
        size,
    };
    paint.validate()?;
    let side = size as usize;
    let mut pixels = vec![0u8; side * side * 4];
    let mut rgb_png = Vec::with_capacity(side * side * 3 + side);
    for y in 0..size {
        rgb_png.push(0);
        for x in 0..size {
            let rgb = paint_texel(&paint, x, y, size, size);
            let idx = (y as usize * side + x as usize) * 4;
            pixels[idx] = rgb[0];
            pixels[idx + 1] = rgb[1];
            pixels[idx + 2] = rgb[2];
            pixels[idx + 3] = 255;
            rgb_png.extend_from_slice(&rgb);
        }
    }
    Ok(BakedTexture {
        width: size,
        height: size,
        pattern,
        base_color,
        accent_color,
        pixels,
        png_rgb: encode_png_rgb(size, size, &rgb_png),
        covered_fraction: 1.0,
    })
}

/// Compute the layout for the requested UV method and bake the texture from it.
pub fn bake_fabric_texture_with_layout(
    result: &SimulationResult,
    paint: &FabricPaint,
    uv_method: UvMethod,
) -> Result<BakedTexture> {
    let layout = compute_uv_layout(result, uv_method)?;
    bake_fabric_texture(result, &layout, paint)
}

/// Write the baked PNG and return the number of bytes written.
pub fn write_texture_png(texture: &BakedTexture, path: &Path) -> Result<usize> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, &texture.png_rgb)?;
    Ok(texture.png_rgb.len())
}

/// Build an MTL library that references a single painted diffuse map.
pub fn fabric_paint_mtl(texture: &BakedTexture, mtl_name: &str, png_name: &str) -> String {
    let [r, g, b] = texture.base_color;
    format!(
        "# Muslin fabric paint material library\nnewmtl {mtl_name}\nKa 0.000 0.000 0.000\nKd {:.4} {:.4} {:.4}\nKs 0.050 0.050 0.050\nNs 40\nPr 0.82\nPm 0.000\nd 1.0\nillum 2\nmap_Kd {png_name}\n",
        r as f64 / 255.0,
        g as f64 / 255.0,
        b as f64 / 255.0
    )
}

fn retopo_normals(mesh: &RetopoMesh) -> Vec<Vec3> {
    if mesh.normals.len() == mesh.positions_m.len() {
        return mesh.normals.clone();
    }
    let mut normals = vec![Vec3::zero(); mesh.positions_m.len()];
    for quad in &mesh.quads {
        let a = quad[0] as usize;
        let b = quad[1] as usize;
        let c = quad[2] as usize;
        let d = quad[3] as usize;
        if a >= normals.len() || b >= normals.len() || c >= normals.len() || d >= normals.len() {
            continue;
        }
        let n = (mesh.positions_m[b] - mesh.positions_m[a])
            .cross(mesh.positions_m[c] - mesh.positions_m[a])
            + (mesh.positions_m[c] - mesh.positions_m[a])
                .cross(mesh.positions_m[d] - mesh.positions_m[a]);
        for &i in &[a, b, c, d] {
            normals[i] += n;
        }
    }
    normals
        .into_iter()
        .map(|n| {
            let unit = n.normalize_or_zero();
            if unit.length_sq() > 0.5 {
                unit
            } else {
                Vec3::up()
            }
        })
        .collect()
}

/// Build a textured quad OBJ for a retopologised mesh: UVs, normals, per-piece groups, `mtllib`,
/// and one `usemtl` material with `map_Kd`.
pub fn textured_retopo_obj_string(
    mesh: &RetopoMesh,
    texture: &BakedTexture,
    mtl_name: &str,
    png_name: &str,
) -> Result<String> {
    if mesh.positions_m.is_empty() || mesh.quads.is_empty() {
        return Err(MuslinError::Export(
            "cannot export textured retopo OBJ: mesh has no quads".to_owned(),
        ));
    }
    if mesh.uvs.len() != mesh.positions_m.len() {
        return Err(MuslinError::Export(
            "cannot export textured retopo OBJ: UV count does not match vertex count".to_owned(),
        ));
    }
    let normals = retopo_normals(mesh);
    let mut out = String::new();
    let _ = writeln!(out, "# Muslin textured retopologised cloth mesh");
    let _ = writeln!(out, "# units: metres, Y up, UV atlas: 0..1");
    let _ = writeln!(out, "# texture: {}", texture.pattern);
    let _ = writeln!(out, "# diffuse map: {png_name}");
    let _ = writeln!(out, "# texture size: {}x{}", texture.width, texture.height);
    let _ = writeln!(out, "mtllib {mtl_name}");
    let _ = writeln!(out, "o muslin_cloth_retopo");
    let _ = writeln!(out, "usemtl muslin_fabric_paint");
    for p in &mesh.positions_m {
        let _ = writeln!(out, "v {:.6} {:.6} {:.6}", p.x, p.y, p.z);
    }
    for uv in &mesh.uvs {
        let _ = writeln!(out, "vt {:.6} {:.6}", uv[0], uv[1]);
    }
    for n in &normals {
        let _ = writeln!(out, "vn {:.6} {:.6} {:.6}", n.x, n.y, n.z);
    }
    let max_piece = mesh.quad_pieces.iter().copied().max().unwrap_or(0);
    for piece in 0..=max_piece {
        let _ = writeln!(out, "g piece_{piece}");
        for (quad, &owner) in mesh.quads.iter().zip(&mesh.quad_pieces) {
            if owner != piece {
                continue;
            }
            let a = quad[0] as usize + 1;
            let b = quad[1] as usize + 1;
            let c = quad[2] as usize + 1;
            let d = quad[3] as usize + 1;
            let _ = writeln!(out, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c} {d}/{d}/{d}");
        }
    }
    Ok(out)
}

/// Write a textured retopology OBJ plus its `.mtl` and `_texture.png` sidecar files beside it.
/// Returns the OBJ byte count.
pub fn write_textured_retopo_obj(
    mesh: &RetopoMesh,
    texture: &BakedTexture,
    obj_path: &Path,
) -> Result<usize> {
    let mtl_path = obj_path.with_extension("mtl");
    let stem = obj_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("muslin_retopo");
    let mtl_name = mtl_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("muslin_retopo.mtl")
        .to_owned();
    let png_name = format!("{stem}_texture.png");
    let obj = textured_retopo_obj_string(mesh, texture, &mtl_name, &png_name)?;
    let mtl = fabric_paint_mtl(texture, "muslin_fabric_paint", &png_name);
    let dir = obj_path.parent().unwrap_or_else(|| Path::new("."));
    if !dir.as_os_str().is_empty() {
        fs::create_dir_all(dir)?;
    }
    fs::write(&mtl_path, mtl)?;
    write_texture_png(texture, &dir.join(&png_name))?;
    fs::write(obj_path, &obj)?;
    Ok(obj.len())
}

// ---- PNG encoder (stored deflate blocks, RGB 8-bit) ----

fn png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in bytes {
        a = (a + byte as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn encode_png_rgb(width: u32, height: u32, filtered_rows: &[u8]) -> Vec<u8> {
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    png_chunk(&mut out, b"IHDR", &ihdr);
    let mut zlib = vec![0x78, 0x01];
    let mut offset = 0usize;
    loop {
        let len = (filtered_rows.len() - offset).min(65_535);
        let end = offset + len;
        let last = end == filtered_rows.len();
        zlib.push(if last { 1 } else { 0 });
        zlib.extend_from_slice(&(len as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(len as u16)).to_le_bytes());
        zlib.extend_from_slice(&filtered_rows[offset..end]);
        offset = end;
        if last {
            break;
        }
    }
    zlib.extend_from_slice(&adler32(filtered_rows).to_be_bytes());
    png_chunk(&mut out, b"IDAT", &zlib);
    png_chunk(&mut out, b"IEND", &[]);
    out
}
