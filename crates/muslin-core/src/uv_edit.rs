//! Manual UV seam and packing editor state.
//!
//! The edit document stores hand-picked per-edge seams and per-island transforms. It is
//! embedded in the `.muslin` pattern document (`Pattern::uv_edit`) and can also be written as
//! a standalone `muslin-uv-edit` JSON file. Applying the document cuts the manual seams in
//! addition to the automatic seam lines, flattens and packs the islands, then applies each
//! island's move/rotate/scale transform. Undo and redo snapshots are saved in the document so
//! they survive save and load.

use crate::error::{MuslinError, Result};
use crate::math::Vec2;
use crate::sim::SimulationResult;
use crate::uv::{
    measure_layout_distortion, seam_aware_uv_layout_with_seams, triangle_uvs, uv_island_uv_slots,
    uv_overlap_report_with_seams, UvLayout, UvOverlapReport,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// Format tag for standalone UV edit documents.
pub const UV_EDIT_FORMAT: &str = "muslin-uv-edit";
/// Schema version for UV edit documents.
pub const UV_EDIT_VERSION: u32 = 1;
/// Maximum number of undo snapshots kept in the document.
pub const UV_EDIT_HISTORY_LIMIT: usize = 32;

/// Per-island transform in UV units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UvIslandTransform {
    /// Island index in the layout island list.
    pub island: usize,
    /// Translation in UV units.
    #[serde(default)]
    pub offset: [f64; 2],
    /// Rotation in degrees about the island bounding-box centre.
    #[serde(default)]
    pub rotation_deg: f64,
    /// Uniform scale about the island bounding-box centre.
    #[serde(default = "default_island_scale")]
    pub scale: f64,
}

fn default_island_scale() -> f64 {
    1.0
}

impl UvIslandTransform {
    /// True when the transform does nothing.
    pub fn is_identity(&self) -> bool {
        self.offset[0].abs() <= 1e-12
            && self.offset[1].abs() <= 1e-12
            && self.rotation_deg.abs() <= 1e-12
            && (self.scale - 1.0).abs() <= 1e-12
    }
}

/// Snapshot of the editable UV state, used for undo and redo.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UvEditSnapshot {
    /// Manual seam edges as unordered vertex pairs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub manual_seams: Vec<[u32; 2]>,
    /// Island transforms.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transforms: Vec<UvIslandTransform>,
}

/// Manual UV seam and packing edit document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UvEditDocument {
    /// Format tag: always `muslin-uv-edit` for standalone files.
    pub format: String,
    /// Schema version.
    pub version: u32,
    /// Pattern name this edit belongs to.
    #[serde(default)]
    pub pattern: String,
    /// Vertex count of the simulated mesh the seams refer to.
    pub vertex_count: usize,
    /// Triangle count of the simulated mesh the seams refer to.
    pub triangle_count: usize,
    /// Manual seam edges as unordered vertex pairs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub manual_seams: Vec<[u32; 2]>,
    /// Per-island move/rotate/scale transforms.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transforms: Vec<UvIslandTransform>,
    /// Undo stack, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub undo: Vec<UvEditSnapshot>,
    /// Redo stack, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub redo: Vec<UvEditSnapshot>,
    /// Last measured island count, when the document has been applied.
    #[serde(default)]
    pub island_count: usize,
    /// Last measured overlap report, when the document has been applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlap: Option<UvOverlapReport>,
}

impl UvEditDocument {
    /// Create an empty edit document bound to a simulation result.
    pub fn new(pattern: impl Into<String>, result: &SimulationResult) -> Self {
        Self {
            format: UV_EDIT_FORMAT.to_owned(),
            version: UV_EDIT_VERSION,
            pattern: pattern.into(),
            vertex_count: result.positions_m.len(),
            triangle_count: result.triangles.len(),
            manual_seams: Vec::new(),
            transforms: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            island_count: 0,
            overlap: None,
        }
    }

    /// Validate format, version, and counts against a simulation result.
    pub fn validate_against(&self, result: &SimulationResult) -> Result<()> {
        if self.version != UV_EDIT_VERSION {
            return Err(MuslinError::Export(format!(
                "unsupported UV edit document version {} (expected {UV_EDIT_VERSION})",
                self.version
            )));
        }
        if self.vertex_count != result.positions_m.len()
            || self.triangle_count != result.triangles.len()
        {
            return Err(MuslinError::Export(format!(
                "UV edit document does not match this mesh: document has {} vertices and {} triangles, mesh has {} vertices and {} triangles",
                self.vertex_count,
                self.triangle_count,
                result.positions_m.len(),
                result.triangles.len()
            )));
        }
        for &[a, b] in &self.manual_seams {
            validate_mesh_edge(result, a, b)?;
        }
        Ok(())
    }

    /// Canonical seam set.
    pub fn seam_set(&self) -> BTreeSet<(u32, u32)> {
        self.manual_seams
            .iter()
            .map(|&[a, b]| canonical_edge(a, b))
            .collect()
    }

    fn snapshot(&self) -> UvEditSnapshot {
        UvEditSnapshot {
            manual_seams: self.manual_seams.clone(),
            transforms: self.transforms.clone(),
        }
    }

    fn restore(&mut self, snapshot: UvEditSnapshot) {
        self.manual_seams = snapshot.manual_seams;
        self.manual_seams.sort_unstable();
        self.manual_seams.dedup();
        self.transforms = snapshot.transforms;
    }

    fn push_undo(&mut self) {
        let snapshot = self.snapshot();
        self.undo.push(snapshot);
        if self.undo.len() > UV_EDIT_HISTORY_LIMIT {
            let excess = self.undo.len() - UV_EDIT_HISTORY_LIMIT;
            self.undo.drain(..excess);
        }
        self.redo.clear();
    }

    fn transform_mut(&mut self, island: usize) -> Option<&mut UvIslandTransform> {
        if let Some(index) = self
            .transforms
            .iter()
            .position(|transform| transform.island == island)
        {
            return self.transforms.get_mut(index);
        }
        self.transforms.push(UvIslandTransform {
            island,
            offset: [0.0, 0.0],
            rotation_deg: 0.0,
            scale: 1.0,
        });
        self.transforms.last_mut()
    }

    fn prune_transforms(&mut self) {
        self.transforms.retain(|transform| !transform.is_identity());
        self.transforms.sort_by(|a, b| {
            a.island.cmp(&b.island).then_with(|| {
                a.offset
                    .partial_cmp(&b.offset)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        });
    }

    /// Transform for an island, or the identity when the island is untouched.
    pub fn island_transform(&self, island: usize) -> UvIslandTransform {
        self.transforms
            .iter()
            .find(|transform| transform.island == island)
            .cloned()
            .unwrap_or(UvIslandTransform {
                island,
                offset: [0.0, 0.0],
                rotation_deg: 0.0,
                scale: 1.0,
            })
    }

    /// Mark a mesh edge as a manual UV seam. Returns false when it was already marked.
    pub fn mark_seam(&mut self, result: &SimulationResult, a: u32, b: u32) -> Result<bool> {
        self.validate_against(result)?;
        validate_mesh_edge(result, a, b)?;
        let key = canonical_edge(a, b);
        if self
            .manual_seams
            .iter()
            .any(|&pair| canonical_edge(pair[0], pair[1]) == key)
        {
            return Ok(false);
        }
        self.push_undo();
        self.manual_seams.push([key.0, key.1]);
        self.manual_seams.sort_unstable();
        Ok(true)
    }

    /// Unmark a mesh edge seam. Returns false when it was not marked.
    pub fn unmark_seam(&mut self, result: &SimulationResult, a: u32, b: u32) -> Result<bool> {
        self.validate_against(result)?;
        let key = canonical_edge(a, b);
        let before = self.manual_seams.len();
        self.manual_seams
            .retain(|&pair| canonical_edge(pair[0], pair[1]) != key);
        if self.manual_seams.len() == before {
            return Ok(false);
        }
        // Record the pre-change state (with the seam present).
        let mut previous = self.snapshot();
        previous.manual_seams.push([key.0, key.1]);
        previous.manual_seams.sort_unstable();
        self.undo.push(previous);
        if self.undo.len() > UV_EDIT_HISTORY_LIMIT {
            let excess = self.undo.len() - UV_EDIT_HISTORY_LIMIT;
            self.undo.drain(..excess);
        }
        self.redo.clear();
        Ok(true)
    }

    fn validate_island(&self, island: usize, island_count: usize) -> Result<()> {
        if island >= island_count {
            return Err(MuslinError::Export(format!(
                "island {island} does not exist (layout has {island_count} islands)"
            )));
        }
        Ok(())
    }

    /// Move one island by a UV-space offset.
    pub fn move_island(
        &mut self,
        island: usize,
        dx: f64,
        dy: f64,
        island_count: usize,
    ) -> Result<bool> {
        self.validate_island(island, island_count)?;
        if !dx.is_finite() || !dy.is_finite() {
            return Err(MuslinError::Export(
                "island offset must be finite numbers".to_owned(),
            ));
        }
        if dx.abs() <= 1e-12 && dy.abs() <= 1e-12 {
            return Ok(false);
        }
        self.push_undo();
        let transform = self
            .transform_mut(island)
            .expect("transform_mut always returns an entry");
        transform.offset[0] += dx;
        transform.offset[1] += dy;
        self.prune_transforms();
        Ok(true)
    }

    /// Rotate one island by degrees about its bounding-box centre.
    pub fn rotate_island(
        &mut self,
        island: usize,
        degrees: f64,
        island_count: usize,
    ) -> Result<bool> {
        self.validate_island(island, island_count)?;
        if !degrees.is_finite() {
            return Err(MuslinError::Export(
                "island rotation must be a finite number of degrees".to_owned(),
            ));
        }
        if degrees.abs() <= 1e-12 {
            return Ok(false);
        }
        self.push_undo();
        let transform = self
            .transform_mut(island)
            .expect("transform_mut always returns an entry");
        let mut value = (transform.rotation_deg + degrees) % 360.0;
        if value > 180.0 {
            value -= 360.0;
        } else if value <= -180.0 {
            value += 360.0;
        }
        transform.rotation_deg = value;
        self.prune_transforms();
        Ok(true)
    }

    /// Scale one island by a factor about its bounding-box centre.
    pub fn scale_island(
        &mut self,
        island: usize,
        factor: f64,
        island_count: usize,
    ) -> Result<bool> {
        self.validate_island(island, island_count)?;
        if !factor.is_finite() || factor <= 0.0 {
            return Err(MuslinError::Export(
                "island scale factor must be a positive finite number".to_owned(),
            ));
        }
        if (factor - 1.0).abs() <= 1e-12 {
            return Ok(false);
        }
        self.push_undo();
        let transform = self
            .transform_mut(island)
            .expect("transform_mut always returns an entry");
        transform.scale = (transform.scale * factor).clamp(0.05, 20.0);
        self.prune_transforms();
        Ok(true)
    }

    /// Clear all island transforms and repack from scratch. Returns false when there was
    /// nothing to clear.
    pub fn repack(&mut self) -> bool {
        if self.transforms.is_empty() {
            return false;
        }
        self.push_undo();
        self.transforms.clear();
        true
    }

    /// Undo the last change. Returns false when the undo stack is empty.
    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        let current = self.snapshot();
        self.redo.push(current);
        self.restore(previous);
        true
    }

    /// Redo the next change. Returns false when the redo stack is empty.
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        let current = self.snapshot();
        self.undo.push(current);
        self.restore(next);
        true
    }

    /// Apply the manual seams and island transforms, returning the edited UV layout and its
    /// overlap report. The layout and overlap summary are cached in the document.
    pub fn apply(&mut self, result: &SimulationResult) -> Result<(UvLayout, UvOverlapReport)> {
        self.validate_against(result)?;
        let seams = self.seam_set();
        let mut layout = seam_aware_uv_layout_with_seams(result, &seams)?;
        let island_sets = uv_island_uv_slots(result, &layout, &seams);
        for transform in &self.transforms {
            if transform.island >= layout.islands.len() {
                return Err(MuslinError::Export(format!(
                    "UV edit document transforms island {} but the layout has {} islands",
                    transform.island,
                    layout.islands.len()
                )));
            }
            if !transform.offset[0].is_finite()
                || !transform.offset[1].is_finite()
                || !transform.rotation_deg.is_finite()
                || !transform.scale.is_finite()
                || transform.scale <= 0.0
            {
                return Err(MuslinError::Export(format!(
                    "UV edit document has an invalid transform for island {}",
                    transform.island
                )));
            }
            let Some(vertices) = island_sets.get(transform.island) else {
                continue;
            };
            if vertices.is_empty() {
                continue;
            }
            let mut min_u = f64::INFINITY;
            let mut max_u = f64::NEG_INFINITY;
            let mut min_v = f64::INFINITY;
            let mut max_v = f64::NEG_INFINITY;
            for &vertex in vertices {
                if let Some(uv) = layout.uvs.get(vertex as usize) {
                    min_u = min_u.min(uv[0]);
                    max_u = max_u.max(uv[0]);
                    min_v = min_v.min(uv[1]);
                    max_v = max_v.max(uv[1]);
                }
            }
            let center = [(min_u + max_u) * 0.5, (min_v + max_v) * 0.5];
            let radians = transform.rotation_deg.to_radians();
            let (sin_a, cos_a) = radians.sin_cos();
            for &vertex in vertices {
                let Some(uv) = layout.uvs.get_mut(vertex as usize) else {
                    continue;
                };
                let x = (uv[0] - center[0]) * transform.scale;
                let y = (uv[1] - center[1]) * transform.scale;
                let rx = x * cos_a - y * sin_a;
                let ry = x * sin_a + y * cos_a;
                uv[0] = (center[0] + rx + transform.offset[0]).clamp(0.0, 1.0);
                uv[1] = (center[1] + ry + transform.offset[1]).clamp(0.0, 1.0);
            }
            // Update the stored island rectangle from the transformed bounds.
            let mut new_min_u = f64::INFINITY;
            let mut new_max_u = f64::NEG_INFINITY;
            let mut new_min_v = f64::INFINITY;
            let mut new_max_v = f64::NEG_INFINITY;
            for &vertex in vertices {
                if let Some(uv) = layout.uvs.get(vertex as usize) {
                    new_min_u = new_min_u.min(uv[0]);
                    new_max_u = new_max_u.max(uv[0]);
                    new_min_v = new_min_v.min(uv[1]);
                    new_max_v = new_max_v.max(uv[1]);
                }
            }
            if let Some(info) = layout.islands.get_mut(transform.island) {
                info.atlas_width = (new_max_u - new_min_u).max(0.0);
                info.atlas_height = (new_max_v - new_min_v).max(0.0);
            }
        }
        layout.island_count = layout.islands.len();
        layout.stats = measure_layout_distortion(result, &layout);
        layout.atlas_coverage = layout
            .islands
            .iter()
            .map(|island| island.atlas_width * island.atlas_height)
            .sum::<f64>()
            .clamp(0.0, 1.0);
        let overlap = uv_overlap_report_with_seams(result, &layout, &seams)?;
        self.island_count = layout.islands.len();
        self.overlap = Some(overlap.clone());
        Ok((layout, overlap))
    }

    /// Apply the manual seams and island transforms and return the UV layout without
    /// changing this document. Exporters use this to honour `Pattern::uv_edit`.
    pub fn exported_layout(&self, result: &SimulationResult) -> Result<UvLayout> {
        let mut copy = self.clone();
        let (layout, _) = copy.apply(result)?;
        Ok(layout)
    }

    /// JSON text of this document.
    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Parse a document from JSON and check its format tag and version.
    pub fn from_json(text: &str) -> Result<Self> {
        let document: Self = serde_json::from_str(text)?;
        if document.format != UV_EDIT_FORMAT {
            return Err(MuslinError::Export(format!(
                "unsupported UV edit format '{}' (expected '{UV_EDIT_FORMAT}')",
                document.format
            )));
        }
        if document.version != UV_EDIT_VERSION {
            return Err(MuslinError::Export(format!(
                "unsupported UV edit document version {} (expected {UV_EDIT_VERSION})",
                document.version
            )));
        }
        Ok(document)
    }

    /// Load a standalone UV edit JSON document.
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)?;
        Self::from_json(&text)
    }

    /// Write a standalone UV edit JSON document.
    pub fn save(&self, path: &Path) -> Result<()> {
        let text = self.to_json()?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(path, text.as_bytes())?;
        Ok(())
    }
}

fn canonical_edge(a: u32, b: u32) -> (u32, u32) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

fn validate_mesh_edge(result: &SimulationResult, a: u32, b: u32) -> Result<()> {
    if a == b {
        return Err(MuslinError::Export(
            "seam edge endpoints must be different vertices".to_owned(),
        ));
    }
    let count = result.positions_m.len();
    if a as usize >= count || b as usize >= count {
        return Err(MuslinError::Export(format!(
            "seam edge ({a}, {b}) references a vertex outside the mesh (0..{count})"
        )));
    }
    let key = canonical_edge(a, b);
    let found = result.triangles.iter().any(|triangle| {
        (0..3).any(|k| {
            let x = triangle[k];
            let y = triangle[(k + 1) % 3];
            canonical_edge(x, y) == key
        })
    });
    if !found {
        return Err(MuslinError::Export(format!(
            "edge ({a}, {b}) is not an edge of the simulated mesh"
        )));
    }
    Ok(())
}

/// Unique undirected edges of a simulation result, sorted.
pub fn mesh_edges(result: &SimulationResult) -> Vec<(u32, u32)> {
    let mut set = BTreeSet::new();
    for triangle in &result.triangles {
        for k in 0..3 {
            let a = triangle[k];
            let b = triangle[(k + 1) % 3];
            if a != b {
                set.insert(canonical_edge(a, b));
            }
        }
    }
    set.into_iter().collect()
}

/// Find the mesh edge nearest to a UV-space point (2D atlas picking). Distances are in UV
/// units; returns `None` when the nearest edge is farther than `max_distance`.
pub fn pick_uv_edge(
    result: &SimulationResult,
    layout: &UvLayout,
    uv: [f64; 2],
    max_distance: f64,
) -> Option<(u32, u32)> {
    if uv[0] < 0.0 || uv[0] > 1.0 || uv[1] < 0.0 || uv[1] > 1.0 {
        return None;
    }
    let point = Vec2::new(uv[0], uv[1]);
    let mut seen: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut best: Option<((u32, u32), f64)> = None;
    for (triangle_index, triangle) in result.triangles.iter().enumerate() {
        let corner = triangle_uvs(layout, triangle_index, triangle);
        for k in 0..3 {
            let a = triangle[k];
            let b = triangle[(k + 1) % 3];
            if a == b {
                continue;
            }
            let key = canonical_edge(a, b);
            if !seen.insert(key) {
                continue;
            }
            let (ua, ub) = if key == (a, b) {
                (corner[k], corner[(k + 1) % 3])
            } else {
                (corner[(k + 1) % 3], corner[k])
            };
            let pa = Vec2::new(ua[0], ua[1]);
            let pb = Vec2::new(ub[0], ub[1]);
            let segment = pb - pa;
            let len_sq = segment.length_sq();
            let t = if len_sq <= 1e-18 {
                0.0
            } else {
                ((point - pa).dot(segment) / len_sq).clamp(0.0, 1.0)
            };
            let closest = pa + segment * t;
            let distance = point.distance(closest);
            if distance <= max_distance && best.is_none_or(|(_, d)| distance < d) {
                best = Some(((a, b), distance));
            }
        }
    }
    best.map(|(edge, _)| edge)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{simulate, SimConfig};
    use crate::templates::{create_pattern, TemplateKind};

    fn panel_result() -> SimulationResult {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let config = SimConfig {
            steps: 5,
            spacing_mm: 45.0,
            ..SimConfig::default()
        };
        simulate(&pattern, &config).unwrap()
    }

    #[test]
    fn manual_seam_cuts_a_new_island_and_is_undoable() {
        let result = panel_result();
        let base = seam_aware_uv_layout_with_seams(&result, &BTreeSet::new()).unwrap();
        let mut document = UvEditDocument::new("panel", &result);
        let edges = mesh_edges(&result);
        // Pick an interior edge shared by two triangles.
        let interior = edges
            .iter()
            .find(|&&(a, b)| {
                let count = result
                    .triangles
                    .iter()
                    .filter(|triangle| {
                        (0..3).any(|k| {
                            canonical_edge(triangle[k], triangle[(k + 1) % 3])
                                == canonical_edge(a, b)
                        })
                    })
                    .count();
                count == 2
            })
            .copied()
            .expect("mesh has an interior edge");
        assert!(document.mark_seam(&result, interior.0, interior.1).unwrap());
        assert!(!document.mark_seam(&result, interior.0, interior.1).unwrap());
        let (layout, overlap) = document.apply(&result).unwrap();
        assert_eq!(layout.island_count, base.island_count + 1);
        assert!(overlap.overlap_free);
        assert!(document.undo());
        let (layout, _) = document.apply(&result).unwrap();
        assert_eq!(layout.island_count, base.island_count);
        assert!(document.redo());
        let (layout, _) = document.apply(&result).unwrap();
        assert_eq!(layout.island_count, base.island_count + 1);
    }

    #[test]
    fn island_transforms_repack_and_undo_work_and_round_trip() {
        let result = panel_result();
        let mut document = UvEditDocument::new("panel", &result);
        let (layout, _) = document.apply(&result).unwrap();
        let count = layout.islands.len();
        assert!(document.move_island(0, 0.1, -0.05, count).unwrap());
        assert!(document.rotate_island(0, 30.0, count).unwrap());
        assert!(document.scale_island(0, 0.8, count).unwrap());
        let (edited, _) = document.apply(&result).unwrap();
        assert_ne!(edited.uvs, layout.uvs);
        for uv in &edited.uvs {
            assert!((0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]));
        }
        let json = document.to_json().unwrap();
        let restored = UvEditDocument::from_json(&json).unwrap();
        assert_eq!(restored, document);
        assert!(restored.undo.len() == 3);
        assert!(document.repack());
        let (repacked, _) = document.apply(&result).unwrap();
        assert_eq!(repacked.uvs, layout.uvs);
        assert_eq!(document.undo.len(), 4);
        assert!(document.undo());
        assert_eq!(document.undo.len(), 3);
        assert!(document.redo());
        assert_eq!(document.undo.len(), 4);
        assert!(document.transforms.is_empty());
        assert!(document.move_island(count, 0.1, 0.0, count).is_err());
        assert!(document.rotate_island(0, f64::NAN, count).is_err());
    }

    #[test]
    fn invalid_edges_are_rejected() {
        let result = panel_result();
        let mut document = UvEditDocument::new("panel", &result);
        let count = result.positions_m.len() as u32;
        assert!(document.mark_seam(&result, 0, count).is_err());
        assert!(document.mark_seam(&result, 0, 0).is_err());
        let mut other = UvEditDocument::new("panel", &result);
        other.vertex_count += 1;
        assert!(other.validate_against(&result).is_err());
    }

    #[test]
    fn pick_uv_edge_finds_a_mesh_edge() {
        let result = panel_result();
        let layout = seam_aware_uv_layout_with_seams(&result, &BTreeSet::new()).unwrap();
        let (a, b) = mesh_edges(&result)[10];
        let ua = layout.uvs[a as usize];
        let ub = layout.uvs[b as usize];
        let mid = [(ua[0] + ub[0]) * 0.5, (ua[1] + ub[1]) * 0.5];
        let picked = pick_uv_edge(&result, &layout, mid, 0.2).expect("edge picked");
        assert!(picked == (a, b) || picked == (b, a));
        assert!(pick_uv_edge(&result, &layout, [-0.5, -0.5], 0.2).is_none());
    }
}
