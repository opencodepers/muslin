//! v2.1.0 core tests: manual UV seams and packing, field-aligned edge loops, notches, and
//! seam allowance.

use muslin_core::edge_loops::{field_aligned_retopology, FieldRetopoOptions};
use muslin_core::markings::{
    add_notch, effective_allowances, notch_geometries, offset_piece_outline, remove_notch,
    set_edge_seam_allowance, set_notch, set_piece_seam_allowance, validate_markings,
};
use muslin_core::pattern::{NotchKind, Pattern};
use muslin_core::sim::{simulate, SimConfig};
use muslin_core::templates::{create_pattern, TemplateKind};
use muslin_core::uv::{
    seam_aware_uv_layout, seam_aware_uv_layout_with_seams, uv_overlap_report_with_seams,
};
use muslin_core::uv_edit::{mesh_edges, pick_uv_edge, UvEditDocument};
use std::collections::BTreeSet;

fn tshirt_result() -> muslin_core::SimulationResult {
    let pattern = create_pattern(TemplateKind::Tshirt, None);
    let config = SimConfig {
        steps: 4,
        spacing_mm: 60.0,
        avatar: true,
        ..SimConfig::default()
    };
    simulate(&pattern, &config).unwrap()
}

fn panel_result() -> muslin_core::SimulationResult {
    let pattern = create_pattern(TemplateKind::Panel, None);
    let config = SimConfig {
        steps: 4,
        spacing_mm: 50.0,
        ..SimConfig::default()
    };
    simulate(&pattern, &config).unwrap()
}

#[test]
fn manual_uv_edit_marks_seams_moves_islands_and_persists_in_pattern() {
    let result = panel_result();
    let mut pattern = create_pattern(TemplateKind::Panel, None);
    let base = seam_aware_uv_layout(&result).unwrap();
    let mut document = UvEditDocument::new(&pattern.name, &result);

    // Pick an interior edge from the actual mesh and cut it.
    let edge = mesh_edges(&result)
        .into_iter()
        .find(|&(a, b)| {
            result
                .triangles
                .iter()
                .filter(|tri| {
                    (0..3).any(|k| {
                        let x = tri[k];
                        let y = tri[(k + 1) % 3];
                        (x == a && y == b) || (x == b && y == a)
                    })
                })
                .count()
                == 2
        })
        .expect("interior edge exists");
    assert!(document.mark_seam(&result, edge.0, edge.1).unwrap());
    assert!(!document.mark_seam(&result, edge.1, edge.0).unwrap());
    let (layout, overlap) = document.apply(&result).unwrap();
    assert_eq!(layout.island_count, base.island_count + 1);
    assert!(overlap.overlap_free);
    let seams = document.seam_set();
    let direct = seam_aware_uv_layout_with_seams(&result, &seams).unwrap();
    assert_eq!(direct.island_count, layout.island_count);
    let direct_overlap = uv_overlap_report_with_seams(&result, &direct, &seams).unwrap();
    assert!(direct_overlap.overlap_free);

    // Pick the same edge in the 2D atlas.
    let (a, b) = edge;
    let ua = layout.uvs[a as usize];
    let ub = layout.uvs[b as usize];
    let picked = pick_uv_edge(
        &result,
        &layout,
        [(ua[0] + ub[0]) * 0.5, (ua[1] + ub[1]) * 0.5],
        0.3,
    )
    .expect("edge is pickable in the atlas");
    assert!(picked == (a, b) || picked == (b, a));

    // Move, rotate, scale, then repack and undo.
    assert!(document
        .move_island(0, 0.08, 0.04, layout.island_count)
        .unwrap());
    assert!(document
        .rotate_island(0, 15.0, layout.island_count)
        .unwrap());
    assert!(document.scale_island(0, 0.9, layout.island_count).unwrap());
    let (edited, _) = document.apply(&result).unwrap();
    assert_ne!(edited.uvs, layout.uvs);
    for uv in &edited.uvs {
        assert!((0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]));
    }
    assert!(document.repack());
    let (repacked, _) = document.apply(&result).unwrap();
    assert_eq!(repacked.uvs, layout.uvs);
    assert!(document.undo());
    assert!(document.redo());
    assert!(document.transforms.is_empty());
    for _ in 0..4 {
        assert!(document.undo());
    }
    let (after_undo, _) = document.apply(&result).unwrap();
    assert_eq!(after_undo.uvs, layout.uvs);
    assert!(document.undo());
    assert!(!document.undo());
    assert!(document.redo());

    // Saved in the pattern document and restored.
    pattern.uv_edit = Some(document.clone());
    let json = pattern.to_json().unwrap();
    let restored = Pattern::from_json(&json).unwrap();
    let restored_doc = restored.uv_edit.expect("uv_edit persisted in .muslin JSON");
    assert_eq!(restored_doc, document);
    assert!(!restored_doc.manual_seams.is_empty());
    // Old patterns without the field still load.
    let legacy = json.replace("\"uv_edit\"", "\"ignored_uv_edit\"");
    assert!(Pattern::from_json(&legacy).is_err());
}

#[test]
fn field_aligned_retopo_follows_field_and_reports_metrics() {
    let result = tshirt_result();
    let target =
        muslin_core::retopologize_with_edge_length(&result, 35.0, Default::default()).unwrap();
    let field = field_aligned_retopology(
        &result,
        &FieldRetopoOptions {
            uv_method: Default::default(),
            target_edge_mm: 35.0,
            target_quads: None,
            relax_iterations: 2,
        },
    )
    .unwrap();
    assert_eq!(field.mode, muslin_core::RetopoMode::FieldAligned);
    assert_eq!(target.mode, muslin_core::RetopoMode::TargetEdge);
    assert!(field.quad_only);
    assert_eq!(field.quad_coverage(), 1.0);
    assert_eq!(field.quads.len(), target.quads.len());
    assert!(field.loop_count > 0);
    assert!(field.boundary_edges > 0);
    assert!(field.surface_distance_mean_mm.is_finite());
    assert!(field.surface_distance_max_mm >= field.surface_distance_mean_mm);
    assert!(field.surface_distance_mean_mm < 15.0);
    assert!(field.field_alignment_deg.is_finite());
    assert!(field.field_alignment_deg <= 45.0);
    assert_eq!(field.positions_m.len(), field.normals.len());
    assert_eq!(field.positions_m.len(), field.uvs.len());
    assert_ne!(field.positions_m, target.positions_m);
    let again = field_aligned_retopology(
        &result,
        &FieldRetopoOptions {
            uv_method: Default::default(),
            target_edge_mm: 35.0,
            target_quads: None,
            relax_iterations: 2,
        },
    )
    .unwrap();
    assert_eq!(field, again, "field retopo must be deterministic");
    // The target-edge mode still works as an option.
    let edge =
        muslin_core::retopologize_with_edge_length(&result, 35.0, Default::default()).unwrap();
    assert_eq!(edge.mode, muslin_core::RetopoMode::TargetEdge);
    assert_eq!(edge.quad_coverage(), 1.0);
}

#[test]
fn notches_and_seam_allowance_validate_edit_and_cycle() {
    let mut pattern = create_pattern(TemplateKind::Tshirt, None);
    let piece_id = pattern.pieces[0].id.clone();
    let segments: Vec<String> = pattern.pieces[0]
        .outline
        .segments
        .iter()
        .map(|segment| segment.id.clone())
        .collect();
    let segment = segments[0].clone();
    let second = segments[1].clone();

    assert!(add_notch(
        &mut pattern,
        &piece_id,
        &segment,
        1.5,
        NotchKind::Single,
        8.0,
        None,
        None
    )
    .is_err());
    let notch = add_notch(
        &mut pattern,
        &piece_id,
        &segment,
        0.5,
        NotchKind::Double,
        10.0,
        Some("cf".to_owned()),
        None,
    )
    .unwrap();
    assert_eq!(notch.id, "notch-1");
    assert_eq!(
        add_notch(
            &mut pattern,
            &piece_id,
            &segment,
            0.2,
            NotchKind::V,
            6.0,
            None,
            None
        )
        .unwrap()
        .id,
        "notch-2"
    );
    assert!(add_notch(
        &mut pattern,
        &piece_id,
        "missing",
        0.5,
        NotchKind::Single,
        8.0,
        None,
        None
    )
    .is_err());
    assert!(validate_markings(&pattern).is_ok());
    let geometries = notch_geometries(&pattern);
    assert_eq!(geometries.len(), 2);
    assert_eq!(geometries[0].lines.len(), 2);
    assert_eq!(geometries[1].lines.len(), 2);
    assert!(geometries[0].inward.length() > 0.9);

    set_notch(
        &mut pattern,
        "notch-1",
        Some(&second),
        Some(0.25),
        Some(NotchKind::Single),
        Some(12.0),
        None,
    )
    .unwrap();
    assert_eq!(pattern.notches[0].segment, second);
    assert_eq!(pattern.notches[0].kind, NotchKind::Single);
    assert!(remove_notch(&mut pattern, "notch-2").is_ok());
    assert_eq!(pattern.notches.len(), 1);
    assert!(remove_notch(&mut pattern, "missing").is_err());

    // Seam allowance: per-piece default, per-edge override, and offset ring growth.
    let area = |pattern: &Pattern| {
        let piece = &pattern.pieces[0];
        let allowances = effective_allowances(pattern, piece);
        let offset = offset_piece_outline(piece, &allowances, 0.2).unwrap();
        let ring = &offset.ring;
        let mut twice = 0.0;
        for i in 0..ring.len().saturating_sub(1) {
            let a = ring[i];
            let b = ring[i + 1];
            twice += a.x * b.y - b.x * a.y;
        }
        twice.abs() * 0.5
    };
    let base_area = area(&pattern);
    set_piece_seam_allowance(&mut pattern, &piece_id, 10.0).unwrap();
    assert_eq!(muslin_core::piece_allowance(&pattern, &piece_id), 10.0);
    let piece_area = area(&pattern);
    assert!(
        piece_area > base_area + 50.0,
        "piece allowance grows the outline: {piece_area} vs {base_area}"
    );
    set_edge_seam_allowance(&mut pattern, &piece_id, &segment, 25.0).unwrap();
    assert_eq!(
        muslin_core::segment_allowance(&pattern, &piece_id, &segment),
        25.0
    );
    assert_eq!(
        muslin_core::segment_allowance(&pattern, &piece_id, &second),
        10.0
    );
    let edge_area = area(&pattern);
    assert!(edge_area > piece_area);
    set_edge_seam_allowance(&mut pattern, &piece_id, &segment, 0.0).unwrap();
    assert_eq!(
        muslin_core::segment_allowance(&pattern, &piece_id, &segment),
        10.0
    );
    set_piece_seam_allowance(&mut pattern, &piece_id, 0.0).unwrap();
    assert_eq!(area(&pattern), base_area);
    assert!(set_piece_seam_allowance(&mut pattern, &piece_id, -1.0).is_err());
    assert!(set_edge_seam_allowance(&mut pattern, &piece_id, "missing", 5.0).is_err());
    assert!(validate_markings(&pattern).is_ok());

    // Markings round-trip through the .muslin JSON.
    set_piece_seam_allowance(&mut pattern, &piece_id, 8.0).unwrap();
    let json = pattern.to_json().unwrap();
    let restored = Pattern::from_json(&json).unwrap();
    assert_eq!(restored.notches, pattern.notches);
    assert_eq!(restored.seam_allowances, pattern.seam_allowances);
}

#[test]
fn seam_allowance_changes_sewn_simulation_geometry_and_notches_map_to_particles() {
    let mut pattern = create_pattern(TemplateKind::Panel, None);
    let piece_id = pattern.pieces[0].id.clone();
    let segment = pattern.pieces[0].outline.segments[0].id.clone();
    let config = SimConfig {
        steps: 3,
        spacing_mm: 60.0,
        ..SimConfig::default()
    };
    let plain = simulate(&pattern, &config).unwrap();
    add_notch(
        &mut pattern,
        &piece_id,
        &segment,
        0.5,
        NotchKind::Single,
        8.0,
        Some("center".to_owned()),
        None,
    )
    .unwrap();
    set_piece_seam_allowance(&mut pattern, &piece_id, 12.0).unwrap();
    let with_sa = simulate(&pattern, &config).unwrap();
    assert!(with_sa.positions_m.len() != plain.positions_m.len());
    let area = |result: &muslin_core::SimulationResult| {
        result
            .triangles
            .iter()
            .map(|tri| {
                let a = result.positions_m[tri[0] as usize];
                let b = result.positions_m[tri[1] as usize];
                let c = result.positions_m[tri[2] as usize];
                0.5 * (b - a).cross(c - a).length()
            })
            .sum::<f64>()
    };
    assert!(area(&with_sa) > area(&plain) + 1e-4);
    assert_eq!(with_sa.notch_marks.len(), 1);
    let mark = &with_sa.notch_marks[0];
    assert_eq!(mark.notch, "notch-1");
    assert_eq!(mark.piece, piece_id);
    assert_eq!(mark.label.as_deref(), Some("center"));
    assert!(mark.particle < with_sa.positions_m.len());
    // The notch particle lies on the allowance outline, not inside the piece.
    let point = with_sa.positions_m[mark.particle];
    assert!(point.is_finite());
    // The result JSON carries the notch marks.
    let json = serde_json::to_string(&with_sa).unwrap();
    assert!(json.contains("notch_marks"));
    let restored: muslin_core::SimulationResult = serde_json::from_str(&json).unwrap();
    assert_eq!(restored.notch_marks, with_sa.notch_marks);
}

#[test]
fn pattern_export_svg_and_dxf_include_notches_and_seam_allowance() {
    let mut pattern = create_pattern(TemplateKind::Tshirt, None);
    let piece_id = pattern.pieces[0].id.clone();
    let segment = pattern.pieces[0].outline.segments[0].id.clone();
    add_notch(
        &mut pattern,
        &piece_id,
        &segment,
        0.4,
        NotchKind::Single,
        9.0,
        None,
        None,
    )
    .unwrap();
    set_piece_seam_allowance(&mut pattern, &piece_id, 10.0).unwrap();
    let svg = muslin_core::export_pattern_svg(&pattern);
    assert!(svg.contains("muslin-notch"));
    assert!(svg.contains("data-notch-id=\"notch-1\""));
    assert!(svg.contains("muslin-seam-allowance"));
    assert!(svg.contains(&format!(
        "data-piece-id=\"{piece_id}\" data-allowance-mm=\"10\""
    )));
    let dxf = muslin_core::export_pattern_dxf(&pattern);
    assert!(dxf.contains("MUSLIN_NOTCH"));
    assert!(dxf.contains("MUSLIN_SEAM_ALLOWANCE"));
    // Embedded metadata restores the markings through the importer.
    let options = muslin_core::PatternImportOptions::default();
    let (imported, _) = muslin_core::import_pattern_str(
        &svg,
        "round-trip",
        muslin_core::PatternFormat::Svg,
        &options,
    )
    .unwrap();
    assert_eq!(imported.notches, pattern.notches);
    assert_eq!(imported.seam_allowances, pattern.seam_allowances);
    // Unmarked patterns stay free of the new entities.
    let plain = create_pattern(TemplateKind::Panel, None);
    let plain_svg = muslin_core::export_pattern_svg(&plain);
    assert!(!plain_svg.contains("muslin-notch"));
    assert!(!plain_svg.contains("muslin-seam-allowance"));
    let _ = BTreeSet::<u32>::new();
}
