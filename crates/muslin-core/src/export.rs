//! Exporters: Wavefront OBJ for cloth meshes and a software SVG preview.
//!
//! The SVG preview is an orthographic projection with flat Lambert shading. It is a headless
//! preview generated from real simulation output, not a screenshot of a GUI.

use crate::decimate::{process_mesh, MeshProcessOptions};
use crate::error::{MuslinError, Result};
use crate::fbx::export_fbx_string;
use crate::math::Vec3;
use crate::meshio::{mesh_document_from_processed, MeshDocument, MeshMaterial};
use crate::sim::{SimulationFrame, SimulationResult};
use crate::uv::{compute_uv_layout, shelf_uv_layout, UvDistortionStats, UvLayout, UvMethod};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// Compact summary of a UV layout for export reports.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UvLayoutSummary {
    /// Layout method.
    pub method: UvMethod,
    /// Number of UV islands.
    pub island_count: usize,
    /// Number of seam edges cut.
    pub seam_cut_edges: usize,
    /// Number of boundary edges cut.
    pub boundary_cut_edges: usize,
    /// Padding between islands in UV units.
    pub atlas_padding: f64,
    /// Fraction of the square atlas covered by islands.
    pub atlas_coverage: f64,
    /// Number of islands that used the fallback projection.
    pub fallback_count: usize,
    /// Distortion statistics.
    pub stats: UvDistortionStats,
}

impl From<&UvLayout> for UvLayoutSummary {
    fn from(layout: &UvLayout) -> Self {
        Self {
            method: layout.method,
            island_count: layout.island_count,
            seam_cut_edges: layout.seam_cut_edges,
            boundary_cut_edges: layout.boundary_cut_edges,
            atlas_padding: layout.atlas_padding,
            atlas_coverage: layout.atlas_coverage,
            fallback_count: layout.fallback_count,
            stats: layout.stats.clone(),
        }
    }
}

/// UV distortion and mesh-quality report for an export configuration. `uv_shelf` is the legacy
/// shelf layout (before), `uv` is the selected layout (after), and `mesh` carries triangle counts
/// and quality before/after decimation/remesh.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ExportDiagnostics {
    /// Legacy shelf-packed layout statistics.
    pub uv_shelf: UvLayoutSummary,
    /// Selected UV layout statistics.
    pub uv: UvLayoutSummary,
    /// Mesh processing report before/after.
    pub mesh: crate::decimate::MeshProcessReport,
}

/// Compute UV and mesh-processing diagnostics without writing files.
pub fn export_diagnostics(
    result: &SimulationResult,
    options: &ObjOptions,
) -> Result<ExportDiagnostics> {
    result.validate()?;
    options.process.validate()?;
    let shelf = shelf_uv_layout(result)?;
    let selected = export_uv_layout(result, options)?;
    let (processed, _) =
        processed_for_layout(result, &selected, options, options.uv_edit.is_some())?;
    Ok(ExportDiagnostics {
        uv_shelf: UvLayoutSummary::from(&shelf),
        uv: UvLayoutSummary::from(&selected),
        mesh: processed.report,
    })
}

/// Which vertex positions a cloth mesh export writes.
///
/// `Draped` is the default and writes the final simulated cloth particle positions (the same
/// 3D state the viewport shows). `Flat` writes the cloth mesh laid flat in the pattern plane:
/// the rest positions of the same particles, Z = 0, in metres, with the seam-allowance offset
/// outline and pleat/dart rest offsets that were meshed. Neither state writes the avatar,
/// floor, sewing thread or simulation frames; `Flat` never writes baked animation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MeshState {
    /// Final simulated cloth particle positions in metres (3D drape).
    #[default]
    Draped,
    /// Rest positions of the cloth particles in the pattern plane, Z = 0, metres.
    Flat,
}

impl MeshState {
    /// Identifier used in files, CLI flags, and reports.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draped => "draped",
            Self::Flat => "flat",
        }
    }

    /// Human-readable header note for exported OBJ files.
    pub fn obj_note(self) -> &'static str {
        match self {
            Self::Draped => {
                "draped (final simulated cloth particle positions, metres, Y up; no avatar, floor, sewing thread or simulation frames)"
            }
            Self::Flat => {
                "flat pattern (pattern rest positions in the pattern plane, Z = 0, metres, Y up; includes the seam-allowance offset outline and pleat/dart rest offsets; no drape, no animation, no avatar or floor)"
            }
        }
    }
}

/// Result of a mesh export with `mesh_state` applied. For `Flat`, positions come from
/// `pattern_positions_mm` (mm to metres, Z = 0), frames are cleared so no animation is baked,
/// and trim and buttonhole vertices are re-evaluated on the flat cloth positions.
pub(crate) fn positioned_result(
    result: &SimulationResult,
    state: MeshState,
) -> Result<std::borrow::Cow<'_, SimulationResult>> {
    result.validate()?;
    match state {
        MeshState::Draped => Ok(std::borrow::Cow::Borrowed(result)),
        MeshState::Flat => {
            if result.pattern_positions_mm.len() != result.positions_m.len()
                || result.pattern_positions_mm.is_empty()
            {
                return Err(MuslinError::Export(
                    "flat pattern export needs pattern positions for every particle".to_owned(),
                ));
            }
            let flat_positions: Vec<Vec3> = result
                .pattern_positions_mm
                .iter()
                .map(|p| Vec3::new(p.x * 0.001, p.y * 0.001, 0.0))
                .collect();
            let mut flat = result.clone();
            flat.positions_m = flat_positions.clone();
            flat.frames.clear();
            for trim in &mut flat.trims {
                trim.vertices = trim.evaluated_vertices(&flat_positions, &result.triangles);
            }
            for hole in &mut flat.buttonholes {
                hole.vertices = hole.evaluated_vertices(&flat_positions, &result.triangles);
            }
            Ok(std::borrow::Cow::Owned(flat))
        }
    }
}

/// Options for mesh OBJ/FBX export.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjOptions {
    /// UV layout method; defaults to seam-aware unwrapping.
    pub uv_method: UvMethod,
    /// Optional decimation and uniform remesh applied to the exported mesh.
    pub process: MeshProcessOptions,
    /// Optional manual UV edit (`Pattern::uv_edit`). When set, exports use the edited layout.
    pub uv_edit: Option<crate::uv_edit::UvEditDocument>,
    /// Vertex positions to write: the 3D drape (default) or the flat pattern layout.
    /// Applies to OBJ exports; FBX export ignores this field and keeps the draped mesh.
    pub mesh_state: MeshState,
}

/// Select the UV layout for an OBJ/FBX export: the manual `Pattern::uv_edit` layout when
/// present, otherwise the automatic layout for `options.uv_method`. A manual edit is carried
/// through decimation and remesh: the mesh is split along the manual UV seams first and the
/// split mesh then goes through the same collapse and remesh steps with its manual UVs.
fn export_uv_layout(result: &SimulationResult, options: &ObjOptions) -> Result<UvLayout> {
    match &options.uv_edit {
        Some(edit) => edit.exported_layout(result),
        None => compute_uv_layout(result, options.uv_method),
    }
}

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

/// Process the export mesh for a selected layout. A manual UV edit with seam cuts splits
/// vertices where the layout has per-corner UVs and then applies the requested decimation or
/// remesh to the split mesh; automatic layouts go through normal mesh processing. Returns the
/// processed mesh and, for split manual layouts, a map from each output vertex to its source
/// particle index in `result.positions_m`.
fn processed_for_layout(
    result: &SimulationResult,
    layout: &UvLayout,
    options: &ObjOptions,
    manual: bool,
) -> Result<(crate::decimate::ProcessedMesh, Vec<usize>)> {
    if manual {
        if options.process.is_identity() {
            crate::decimate::expand_layout_vertices(result, layout)
        } else {
            crate::decimate::process_manual_layout(result, layout, &options.process)
        }
    } else {
        let processed = process_mesh(result, &layout.uvs, &options.process)?;
        let map = (0..processed.positions_m.len()).collect();
        Ok((processed, map))
    }
}

/// Build a Wavefront OBJ string from a simulation result with seam-aware UVs and fabric
/// materials.
///
/// Positions are in metres, Y is up, vertex normals are area-weighted and smooth, UVs come from
/// the seam-aware layout, and faces are grouped by piece with a `usemtl` material per fabric.
pub fn export_obj_string(result: &SimulationResult) -> Result<String> {
    export_obj_with_options(result, &ObjOptions::default())
}

/// Build a Wavefront OBJ string with explicit UV and mesh-processing options.
pub fn export_obj_with_options(result: &SimulationResult, options: &ObjOptions) -> Result<String> {
    let positioned = positioned_result(result, options.mesh_state)?;
    let result = positioned.as_ref();
    result.validate()?;
    options.process.validate()?;
    let manual_uv = options.uv_edit.is_some();
    let layout = export_uv_layout(result, options)?;
    let (processed, _) = processed_for_layout(result, &layout, options, manual_uv)?;
    let mut doc = mesh_document_from_processed(result, &processed, "muslin-simulation")?;
    crate::meshio::append_trims_to_document(result, &mut doc, &result.positions_m)?;
    write_obj_document(
        result,
        &doc,
        options.uv_method,
        None,
        manual_uv,
        options.mesh_state,
    )
}

fn write_obj_document(
    result: &SimulationResult,
    doc: &MeshDocument,
    uv_method: UvMethod,
    frame_note: Option<&str>,
    manual_uv: bool,
    mesh_state: MeshState,
) -> Result<String> {
    doc.validate()?;
    let mut out = String::new();
    let _ = writeln!(out, "# Muslin {} cloth mesh", result.muslin_version);
    let _ = writeln!(out, "# pattern: {}", result.pattern_name);
    if let Some(note) = frame_note {
        let _ = writeln!(out, "# frame: {note}");
    } else {
        let _ = writeln!(out, "# mesh state: {}", mesh_state.obj_note());
    }
    let _ = writeln!(out, "# units: metres, Y up");
    let _ = writeln!(out, "# uv method: {uv_method}");
    if manual_uv {
        let _ = writeln!(out, "# uv source: manual UV edit (Pattern::uv_edit)");
    }
    let _ = writeln!(out, "# vertices: {}", doc.positions_m.len());
    let _ = writeln!(out, "# triangles: {}", doc.triangles.len());
    let _ = writeln!(out, "o muslin_cloth");
    for p in &doc.positions_m {
        let _ = writeln!(out, "v {:.6} {:.6} {:.6}", p[0], p[1], p[2]);
    }
    for uv in &doc.uvs {
        let _ = writeln!(out, "vt {:.6} {:.6}", uv[0], uv[1]);
    }
    for n in &doc.normals {
        let _ = writeln!(out, "vn {:.6} {:.6} {:.6}", n[0], n[1], n[2]);
    }
    for (group_index, group_name) in doc.groups.iter().enumerate() {
        let _ = writeln!(out, "g {}", sanitize_obj_name(group_name));
        let mut last_material: Option<usize> = None;
        for (ti, tri) in doc.triangles.iter().enumerate() {
            if doc.triangle_groups.get(ti).copied().unwrap_or(0) != group_index {
                continue;
            }
            let material = doc.triangle_materials.get(ti).copied().unwrap_or(0);
            if last_material != Some(material) {
                let name = doc
                    .materials
                    .get(material)
                    .map(|m| m.name.as_str())
                    .unwrap_or("default");
                let _ = writeln!(out, "usemtl {name}");
                last_material = Some(material);
            }
            let a = tri[0] as usize + 1;
            let b = tri[1] as usize + 1;
            let c = tri[2] as usize + 1;
            let _ = writeln!(out, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}");
        }
    }
    Ok(out)
}

fn frame_normals(positions: &[Vec3], triangles: &[[u32; 3]]) -> Vec<[f64; 3]> {
    let mut normals = vec![Vec3::zero(); positions.len()];
    for triangle in triangles {
        let a = triangle[0] as usize;
        let b = triangle[1] as usize;
        let c = triangle[2] as usize;
        if a >= positions.len() || b >= positions.len() || c >= positions.len() {
            continue;
        }
        let normal = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        normals[a] += normal;
        normals[b] += normal;
        normals[c] += normal;
    }
    normals
        .iter()
        .map(|n| {
            let unit = n.normalize_or_zero();
            let out = if unit.length_sq() > 0.5 {
                unit
            } else {
                Vec3::up()
            };
            [out.x, out.y, out.z]
        })
        .collect()
}

fn export_obj_positions_string(
    result: &SimulationResult,
    positions: &[Vec3],
    frame_note: Option<&str>,
    options: &ObjOptions,
) -> Result<String> {
    result.validate()?;
    options.process.validate()?;
    if positions.len() != result.positions_m.len() {
        return Err(MuslinError::Export(
            "OBJ export position count does not match the result".to_owned(),
        ));
    }
    let manual_uv = options.uv_edit.is_some();
    let layout = export_uv_layout(result, options)?;
    if manual_uv {
        // Carry the manual per-corner layout into the frame with the same split (and, when
        // requested, decimated or remeshed) vertices, using the frame's own positions and normals
        // for the geometry.
        let (processed, source_map) = processed_for_layout(result, &layout, options, true)?;
        let mut doc = mesh_document_from_processed(result, &processed, "muslin-simulation")?;
        let frame_positions: Vec<Vec3> = source_map.iter().map(|&src| positions[src]).collect();
        doc.positions_m = frame_positions.iter().map(|p| [p.x, p.y, p.z]).collect();
        doc.normals = frame_normals(&frame_positions, &processed.triangles);
        crate::meshio::append_trims_to_document(result, &mut doc, positions)?;
        return write_obj_document(
            result,
            &doc,
            options.uv_method,
            frame_note,
            true,
            options.mesh_state,
        );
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
    let groups: Vec<String> = result
        .pieces
        .iter()
        .map(|piece| sanitize_obj_name(&piece.id))
        .collect();
    let mut materials: Vec<MeshMaterial> = Vec::new();
    let mut material_index: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let mut piece_material = Vec::with_capacity(result.pieces.len());
    for piece in &result.pieces {
        let kind = result
            .config
            .piece_fabrics
            .get(&piece.id)
            .copied()
            .unwrap_or(result.config.fabric);
        let fabric_material = kind.material();
        let entry = material_index
            .entry(fabric_material.name.clone())
            .or_insert_with(|| {
                let idx = materials.len();
                materials.push(MeshMaterial::from(&fabric_material));
                idx
            });
        piece_material.push(*entry);
    }
    let mut triangle_groups = Vec::with_capacity(result.triangles.len());
    let mut triangle_materials = Vec::with_capacity(result.triangles.len());
    for (ti, _) in result.triangles.iter().enumerate() {
        let mut owner = 0usize;
        for (piece_index, piece) in result.pieces.iter().enumerate() {
            if ti >= piece.triangle_range[0] && ti < piece.triangle_range[1] {
                owner = piece_index;
                break;
            }
        }
        triangle_groups.push(owner);
        triangle_materials.push(piece_material.get(owner).copied().unwrap_or(0));
    }
    let mut doc = MeshDocument::new(
        "muslin-simulation",
        positions.iter().map(|p| [p.x, p.y, p.z]).collect(),
        normals.iter().map(|n| [n.x, n.y, n.z]).collect(),
        layout.uvs,
        result.triangles.clone(),
        triangle_groups,
        triangle_materials,
        groups,
        materials,
        true,
        true,
    );
    crate::meshio::append_trims_to_document(result, &mut doc, positions)?;
    write_obj_document(
        result,
        &doc,
        options.uv_method,
        frame_note,
        false,
        options.mesh_state,
    )
}

/// Build an ASCII FBX string for a simulation result with seam-aware UVs, fabric materials, and
/// optional decimation/remesh.
pub fn export_fbx_with_options(result: &SimulationResult, options: &ObjOptions) -> Result<String> {
    result.validate()?;
    options.process.validate()?;
    let manual_uv = options.uv_edit.is_some();
    let layout = export_uv_layout(result, options)?;
    let (processed, _) = processed_for_layout(result, &layout, options, manual_uv)?;
    let mut doc = mesh_document_from_processed(result, &processed, "muslin-simulation")?;
    crate::meshio::append_trims_to_document(result, &mut doc, &result.positions_m)?;
    export_fbx_string(&doc, &result.muslin_version)
}

/// Write an ASCII FBX file and return the number of bytes written.
pub fn write_fbx_with_options(
    result: &SimulationResult,
    path: &Path,
    options: &ObjOptions,
) -> Result<usize> {
    let text = export_fbx_with_options(result, options)?;
    write_text(path, &text)
}

/// Build a binary FBX 7.4 file (mesh, and the rig with skin weights and clips when the result
/// carries a rig whose skin matches the exported mesh vertex count).
pub fn export_fbx_binary_with_options(
    result: &SimulationResult,
    options: &ObjOptions,
) -> Result<Vec<u8>> {
    result.validate()?;
    options.process.validate()?;
    let manual_uv = options.uv_edit.is_some();
    let layout = export_uv_layout(result, options)?;
    let (processed, _) = processed_for_layout(result, &layout, options, manual_uv)?;
    let mut doc = mesh_document_from_processed(result, &processed, "muslin-simulation")?;
    crate::meshio::append_trims_to_document(result, &mut doc, &result.positions_m)?;
    let vertex_count = doc.positions_m.len();
    let rig = result.rig.as_ref().filter(|rig| {
        rig.vertex_joints.len() == vertex_count
            && rig.vertex_weights.len() == vertex_count
            && rig.validate(result.positions_m.len()).is_ok()
    });
    crate::fbx_binary::export_fbx_binary_rig(&doc, rig, &result.muslin_version)
}

/// Write a binary FBX 7.4 file and return the number of bytes written.
pub fn write_fbx_binary_with_options(
    result: &SimulationResult,
    path: &Path,
    options: &ObjOptions,
) -> Result<usize> {
    let bytes = export_fbx_binary_with_options(result, options)?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, &bytes)?;
    Ok(bytes.len())
}

/// Build an OBJ string for one captured animation frame. `frame_index` indexes
/// [`SimulationResult::frames`]; use [`export_obj_string`] for the final pose.
pub fn export_obj_frame_string(result: &SimulationResult, frame_index: usize) -> Result<String> {
    export_obj_frame_with_options(result, frame_index, &ObjOptions::default())
}

/// Build an OBJ string for one captured animation frame with explicit UV and mesh options.
/// A manual UV edit (`Pattern::uv_edit`) is carried into the frame with the same per-corner
/// seam cuts and island transforms as the final pose, also when decimation or remesh is
/// requested: frame positions are taken from the source particle of each output vertex.
pub fn export_obj_frame_with_options(
    result: &SimulationResult,
    frame_index: usize,
    options: &ObjOptions,
) -> Result<String> {
    result.validate()?;
    options.process.validate()?;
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
    export_obj_positions_string(result, &frame.positions_m, Some(&note), options)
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

/// Build a Wavefront MTL material library string for the fabrics used by this result.
///
/// Each `newmtl` entry matches the `usemtl` names in the OBJ. Base colour comes from the same
/// artist-facing fabric factors used by glTF/GLB; roughness is mapped to `Ns` and `Pr`, and
/// sheen colour to `Ks` so viewers that ignore one convention still show the fabric.
fn used_fabric_materials(result: &SimulationResult) -> Vec<crate::fabric::FabricMaterial> {
    let mut seen = std::collections::BTreeSet::new();
    let mut materials = Vec::new();
    for piece in &result.pieces {
        let kind = result
            .config
            .piece_fabrics
            .get(&piece.id)
            .copied()
            .unwrap_or(result.config.fabric);
        let material = kind.material();
        if seen.insert(material.name.clone()) {
            materials.push(material);
        }
    }
    materials
}

/// Build the Wavefront MTL text for the fabrics used by a result. Texture paths are omitted;
/// use [`write_obj`] or [`write_obj_with_options`] to write the sidecar `.mtl` together with
/// its generated diffuse and roughness PNG maps.
pub fn export_mtl_string(result: &SimulationResult) -> Result<String> {
    export_mtl_string_with_texture_stem(result, None)
}

fn export_mtl_string_with_texture_stem(
    result: &SimulationResult,
    texture_stem: Option<&str>,
) -> Result<String> {
    result.validate()?;
    let mut out = String::new();
    let _ = writeln!(out, "# Muslin {} material library", result.muslin_version);
    let _ = writeln!(
        out,
        "# artist-facing fabric factors with generated 64x64 procedural maps"
    );
    for material in used_fabric_materials(result) {
        let [r, g, b] = material.base_color;
        let [sr, sg, sb] = material.sheen_color;
        let ns = ((1.0 - material.roughness).clamp(0.0, 1.0) * 900.0 + 20.0).round();
        let _ = writeln!(out, "newmtl {}", material.name);
        let _ = writeln!(out, "Ka 0.000 0.000 0.000");
        let _ = writeln!(out, "Kd {r:.4} {g:.4} {b:.4}");
        let _ = writeln!(out, "Ks {:.4} {:.4} {:.4}", sr * 0.25, sg * 0.25, sb * 0.25);
        let _ = writeln!(out, "Ns {ns:.0}");
        let _ = writeln!(out, "Pr {:.4}", material.roughness);
        let _ = writeln!(out, "Pm {:.4}", material.metallic);
        let _ = writeln!(out, "d 1.0");
        let _ = writeln!(out, "illum 2");
        if let Some(stem) = texture_stem {
            let _ = writeln!(out, "map_Kd {stem}_{}_diffuse.png", material.name);
            let _ = writeln!(out, "map_Pr {stem}_{}_roughness.png", material.name);
        }
        let _ = writeln!(out);
    }
    Ok(out)
}

fn texture_file_names(stem: &str, material: &str) -> (String, String) {
    (
        format!("{stem}_{material}_diffuse.png"),
        format!("{stem}_{material}_roughness.png"),
    )
}

fn fabric_texture_png(material: &crate::fabric::FabricMaterial, roughness_map: bool) -> Vec<u8> {
    const SIZE: usize = 64;
    let mut raw = Vec::with_capacity(SIZE * (SIZE * 3 + 1));
    for y in 0..SIZE {
        raw.push(0);
        for x in 0..SIZE {
            let weave = (((x / 4 + y / 4) % 2) as f32 - 0.5) * 0.06
                + (((x + y * 3) % 5) as f32 - 2.0) * 0.004;
            if roughness_map {
                let value =
                    ((material.roughness + weave * 0.35).clamp(0.0, 1.0) * 255.0).round() as u8;
                raw.extend_from_slice(&[value, value, value]);
            } else {
                let rgb = material.base_color.map(|channel| {
                    ((channel * (1.0 + weave)).clamp(0.0, 1.0) * 255.0).round() as u8
                });
                raw.extend_from_slice(&rgb);
            }
        }
    }
    encode_png_rgb(SIZE as u32, SIZE as u32, &raw)
}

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

fn write_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, bytes)?;
    Ok(())
}

/// Write an OBJ file and its sidecar `.mtl` material library, returning the OBJ byte count.
pub fn write_obj(result: &SimulationResult, path: &Path) -> Result<usize> {
    write_obj_with_options(result, path, &ObjOptions::default())
}

/// Write an OBJ file, its sidecar `.mtl` material library, and return the OBJ byte count.
///
/// The MTL file is written beside the OBJ with the same stem and `.mtl` extension, and the OBJ
/// gains an `mtllib <file>` line. Creating parent folders is handled here.
pub fn write_obj_with_options(
    result: &SimulationResult,
    path: &Path,
    options: &ObjOptions,
) -> Result<usize> {
    let mut text = export_obj_with_options(result, options)?;
    let mtl_path = path.with_extension("mtl");
    let mtl_name = mtl_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("muslin.mtl")
        .to_owned();
    let stem = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("muslin")
        .to_owned();
    let mtl = export_mtl_string_with_texture_stem(result, Some(&stem))?;
    for material in used_fabric_materials(result) {
        let (diffuse_name, roughness_name) = texture_file_names(&stem, &material.name);
        let obj_dir = path.parent().unwrap_or_else(|| Path::new("."));
        write_bytes(
            &obj_dir.join(diffuse_name),
            &fabric_texture_png(&material, false),
        )?;
        write_bytes(
            &obj_dir.join(roughness_name),
            &fabric_texture_png(&material, true),
        )?;
    }
    if !text.contains("\nmtllib ") {
        if let Some(pos) = text.find("\no muslin_cloth") {
            text.insert_str(pos, &format!("\nmtllib {mtl_name}"));
        } else {
            text.push_str(&format!("mtllib {mtl_name}\n"));
        }
    }
    write_text(&mtl_path, &mtl)?;
    write_text(path, &text)
}

/// Baked texture and text payloads for a textured OBJ export.
#[derive(Clone, Debug, PartialEq)]
pub struct TexturedObj {
    /// OBJ text including `mtllib` and `usemtl`.
    pub obj: String,
    /// MTL text with a `map_Kd` entry.
    pub mtl: String,
    /// Baked fabric-paint texture.
    pub texture: crate::texture::BakedTexture,
}

fn build_textured_obj_text(
    result: &SimulationResult,
    options: &ObjOptions,
    paint: &crate::texture::FabricPaint,
    mtl_name: &str,
    png_name: &str,
) -> Result<TexturedObj> {
    let positioned = positioned_result(result, options.mesh_state)?;
    let result = positioned.as_ref();
    result.validate()?;
    options.process.validate()?;
    let manual_uv = options.uv_edit.is_some();
    let layout = export_uv_layout(result, options)?;
    let texture = crate::texture::bake_fabric_texture(result, &layout, paint)?;
    let (processed, _) = processed_for_layout(result, &layout, options, manual_uv)?;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Muslin {} textured cloth mesh",
        result.muslin_version
    );
    let _ = writeln!(out, "# pattern: {}", result.pattern_name);
    let _ = writeln!(out, "# mesh state: {}", options.mesh_state.obj_note());
    let _ = writeln!(out, "# units: metres, Y up, UV atlas: 0..1");
    let _ = writeln!(out, "# uv method: {}", options.uv_method);
    if options.uv_edit.is_some() {
        let _ = writeln!(out, "# uv source: manual UV edit (Pattern::uv_edit)");
    }
    let _ = writeln!(
        out,
        "# texture: {} ({}x{})",
        texture.pattern, texture.width, texture.height
    );
    let _ = writeln!(out, "mtllib {mtl_name}");
    let _ = writeln!(out, "o muslin_cloth");
    let _ = writeln!(out, "usemtl muslin_fabric_paint");
    for p in &processed.positions_m {
        let _ = writeln!(out, "v {:.6} {:.6} {:.6}", p.x, p.y, p.z);
    }
    for uv in &processed.uvs {
        let _ = writeln!(out, "vt {:.6} {:.6}", uv[0], uv[1]);
    }
    for n in &processed.normals {
        let _ = writeln!(out, "vn {:.6} {:.6} {:.6}", n.x, n.y, n.z);
    }
    let max_piece = processed.triangle_pieces.iter().copied().max().unwrap_or(0);
    for piece in 0..=max_piece {
        let _ = writeln!(out, "g piece_{piece}");
        for (ti, tri) in processed.triangles.iter().enumerate() {
            if processed.triangle_pieces.get(ti).copied().unwrap_or(0) != piece {
                continue;
            }
            let a = tri[0] as usize + 1;
            let b = tri[1] as usize + 1;
            let c = tri[2] as usize + 1;
            let _ = writeln!(out, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}");
        }
    }
    let mtl = crate::texture::fabric_paint_mtl(&texture, "muslin_fabric_paint", png_name);
    Ok(TexturedObj {
        obj: out,
        mtl,
        texture,
    })
}

/// Build an OBJ + MTL pair with a baked fabric-paint diffuse map. The OBJ UVs come from the
/// selected UV layout; the MTL references `muslin_fabric_texture.png`.
pub fn export_obj_with_texture(
    result: &SimulationResult,
    options: &ObjOptions,
    paint: &crate::texture::FabricPaint,
) -> Result<TexturedObj> {
    build_textured_obj_text(
        result,
        options,
        paint,
        "muslin.mtl",
        "muslin_fabric_texture.png",
    )
}

/// Write a textured OBJ, its sidecar `.mtl`, and `<stem>_texture.png` beside it. Returns the
/// text payloads (with file names resolving beside `obj_path`).
pub fn write_obj_with_texture(
    result: &SimulationResult,
    obj_path: &Path,
    options: &ObjOptions,
    paint: &crate::texture::FabricPaint,
) -> Result<TexturedObj> {
    let mtl_path = obj_path.with_extension("mtl");
    let stem = obj_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("muslin");
    let mtl_name = mtl_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("muslin.mtl")
        .to_owned();
    let png_name = format!("{stem}_texture.png");
    let payload = build_textured_obj_text(result, options, paint, &mtl_name, &png_name)?;
    let dir = obj_path.parent().unwrap_or_else(|| Path::new("."));
    if !dir.as_os_str().is_empty() {
        fs::create_dir_all(dir)?;
    }
    fs::write(&mtl_path, &payload.mtl)?;
    crate::texture::write_texture_png(&payload.texture, &dir.join(&png_name))?;
    fs::write(obj_path, &payload.obj)?;
    Ok(payload)
}

/// Build an ASCII FBX string whose material block references a baked fabric-paint texture file.
pub fn export_fbx_with_texture(
    result: &SimulationResult,
    options: &ObjOptions,
    paint: &crate::texture::FabricPaint,
) -> Result<String> {
    paint.validate()?;
    let mut text = export_fbx_with_options(result, options)?;
    let texture_block = "    Texture: 4000000, \"Texture::muslin_fabric_paint\", \"\" {\n        Type: \"TextureVideoClip\"\n        Version: 202\n        TextureName: \"Texture::muslin_fabric_paint\"\n        FileName: \"muslin_fabric_texture.png\"\n        RelativeFilename: \"muslin_fabric_texture.png\"\n        Embedded: 0\n    }\n";
    if let Some(pos) = text.rfind("\n}\nConnections:") {
        text.insert_str(pos + 1, texture_block);
    }
    let marker = "    C: \"OO\",0,0\n";
    if text.contains(marker) {
        let insert = format!("{marker}    C: \"OO\",4000000,3000000\n");
        text = text.replacen(marker, &insert, 1);
    }
    Ok(text)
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
        token.split('/').next().unwrap().parse::<usize>().unwrap()
    }

    #[test]
    fn obj_writer_emits_sidecar_mtl_with_fabric_materials() {
        let result = small_drape();
        let dir = std::env::temp_dir().join(format!("muslin-obj-mtl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let obj_path = dir.join("drape.obj");
        let bytes = write_obj(&result, &obj_path).unwrap();
        let obj = std::fs::read_to_string(&obj_path).unwrap();
        assert_eq!(bytes, obj.len());
        assert!(obj.contains("mtllib drape.mtl"));
        let mtl_path = dir.join("drape.mtl");
        let mtl = std::fs::read_to_string(&mtl_path).unwrap();
        assert!(mtl.contains("newmtl fabric_"));
        assert!(mtl.contains("Kd "));
        assert!(mtl.contains("Pr "));
        assert!(mtl.contains("map_Kd drape_fabric_"));
        assert!(mtl.contains("_diffuse.png"));
        assert!(mtl.contains("map_Pr drape_fabric_"));
        assert!(mtl.contains("_roughness.png"));
        let material_name = result.config.fabric.material().name;
        let (diffuse_name, roughness_name) = texture_file_names("drape", &material_name);
        for name in [diffuse_name, roughness_name] {
            let bytes = std::fs::read(dir.join(&name)).unwrap();
            assert!(
                bytes.starts_with(&[0x89, b'P', b'N', b'G']),
                "bad PNG for {name}"
            );
        }
        let obj_bytes = std::fs::read(&obj_path).unwrap();
        assert_eq!(obj_bytes.len(), bytes);
        let _ = std::fs::remove_dir_all(&dir);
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
        assert!(obj.contains("# uv method: seam_aware"));
        assert!(obj.contains("o muslin_cloth"));
        assert!(obj.contains("vt "));
        assert!(obj.contains("usemtl fabric_"));
        let uv_count = obj.lines().filter(|l| l.starts_with("vt ")).count();
        assert_eq!(uv_count, vertex_count);

        for line in &face_lines {
            let parts: Vec<&str> = line.split_whitespace().collect();
            assert_eq!(parts.len(), 4);
            for token in &parts[1..] {
                let fields: Vec<&str> = token.split('/').collect();
                assert_eq!(fields.len(), 3);
                let index = obj_index(token);
                assert!((1..=vertex_count).contains(&index), "bad index {token}");
                let uv_index = fields[1].parse::<usize>().unwrap();
                let normal_index = fields[2].parse::<usize>().unwrap();
                assert!((1..=uv_count).contains(&uv_index));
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

    #[test]
    fn obj_round_trips_through_mesh_import_and_fbx_export() {
        let result = small_drape();
        let obj = export_obj_string(&result).unwrap();
        let doc = crate::meshio::import_obj_string(&obj).unwrap();
        assert_eq!(doc.stats.triangles, result.triangles.len());
        assert_eq!(doc.groups, vec!["front", "back"]);
        assert!(doc.stats.has_uvs && doc.stats.has_normals);
        let fbx = export_fbx_with_options(&result, &ObjOptions::default()).unwrap();
        let fbx_doc = crate::fbx::import_fbx_string(&fbx).unwrap();
        assert_eq!(fbx_doc.stats.triangles, result.triangles.len());
        assert_eq!(fbx_doc.groups, vec!["front", "back"]);
        let decimated = ObjOptions {
            process: MeshProcessOptions {
                decimate_triangles: Some(20),
                remesh: crate::decimate::RemeshMode::None,
                target_edge_mm: None,
            },
            ..ObjOptions::default()
        };
        let small_fbx = export_fbx_with_options(&result, &decimated).unwrap();
        let small_doc = crate::fbx::import_fbx_string(&small_fbx).unwrap();
        assert!(small_doc.stats.triangles < result.triangles.len());
        assert!(small_doc.stats.triangles > 0);
    }
}
