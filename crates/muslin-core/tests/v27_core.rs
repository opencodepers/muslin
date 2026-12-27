//! Round 7 core tests: multi-select of pins, tacks, pleats and seam allowance; edge/seam-target
//! tacks; and manual UV edits kept through decimation and remesh.

use muslin_core::decimate::{process_manual_layout, MeshProcessOptions, RemeshMode};
use muslin_core::edit::{
    add_pin, add_pleat, add_tack, delete_selection, selection_item_anchor, set_tack_edge_target,
    tack_target_polyline, transform_selection, SelectionItem, SelectionTransform,
};
use muslin_core::markings::{piece_allowance, set_edge_seam_allowance, set_piece_seam_allowance};
use muslin_core::math::Vec2;
use muslin_core::mesh::{build_topology, MeshConfig, TackTargetPair};
use muslin_core::sim::{simulate, SimConfig};
use muslin_core::templates::{create_pattern, TemplateKind};
use muslin_core::uv::compute_uv_layout;
use muslin_core::uv_edit::{mesh_edges, UvEditDocument};
use muslin_core::{
    export_gltf_string, export_obj_with_options, GltfOptions, ObjOptions, Pattern, PinGroup,
    PinTarget, Pleat, PleatKind, Tack, TackTarget,
};

fn mapped(point: Vec2, transform: &SelectionTransform) -> Vec2 {
    let (sin, cos) = transform.rotation_deg.to_radians().sin_cos();
    let rel = point - transform.pivot;
    transform.pivot
        + Vec2::new(rel.x * cos - rel.y * sin, rel.x * sin + rel.y * cos)
        + transform.translation
}

fn panel_with_attachments() -> Pattern {
    let mut pattern = create_pattern(TemplateKind::Panel, None);
    add_pin(
        &mut pattern,
        PinGroup {
            id: "pin-point".to_owned(),
            piece: "panel".to_owned(),
            target: PinTarget::Point {
                at: Vec2::new(20.0, 120.0),
            },
            release_step: None,
        },
    )
    .expect("pin added");
    add_tack(
        &mut pattern,
        Tack {
            id: "tack-line".to_owned(),
            name: "Tack to a line".to_owned(),
            piece_a: "panel".to_owned(),
            at_a: Vec2::new(-40.0, 260.0),
            target: TackTarget::Line {
                piece: "panel".to_owned(),
                start: Vec2::new(-100.0, 40.0),
                end: Vec2::new(80.0, 40.0),
            },
            release_step: None,
        },
    )
    .expect("tack added");
    add_pleat(
        &mut pattern,
        Pleat {
            id: "pleat-1".to_owned(),
            name: "Pleat".to_owned(),
            piece: "panel".to_owned(),
            start: Vec2::new(-80.0, 0.0),
            end: Vec2::new(-80.0, 400.0),
            width_mm: 40.0,
            depth_mm: 12.0,
            kind: PleatKind::Knife,
            count: 1,
            spacing_mm: 0.0,
            fold_direction: 1,
        },
    )
    .expect("pleat added");
    set_piece_seam_allowance(&mut pattern, "panel", 10.0).expect("piece allowance");
    set_edge_seam_allowance(&mut pattern, "panel", "bottom", 15.0).expect("edge allowance");
    pattern
}

#[test]
fn transform_selection_moves_pins_tacks_and_pleats_and_keeps_seam_allowance() {
    let mut pattern = panel_with_attachments();
    let transform = SelectionTransform {
        pivot: Vec2::new(10.0, 20.0),
        translation: Vec2::new(8.0, -6.0),
        rotation_deg: 40.0,
    };
    let items = vec![
        SelectionItem::Pin {
            pin: "pin-point".to_owned(),
        },
        SelectionItem::Tack {
            tack: "tack-line".to_owned(),
        },
        SelectionItem::Pleat {
            pleat: "pleat-1".to_owned(),
        },
        SelectionItem::SeamAllowance {
            piece: "panel".to_owned(),
        },
    ];
    let moved = transform_selection(&mut pattern, &items, &transform).expect("transform applies");
    assert_eq!(moved, 3, "the seam allowance has no free position");
    pattern.validate().expect("pattern stays valid");

    let pin = pattern.pins.iter().find(|p| p.id == "pin-point").unwrap();
    match &pin.target {
        PinTarget::Point { at } => {
            assert!(at.distance(mapped(Vec2::new(20.0, 120.0), &transform)) < 1e-9)
        }
        other => panic!("pin target changed: {other:?}"),
    }
    let tack = pattern.tacks.iter().find(|t| t.id == "tack-line").unwrap();
    assert!(
        tack.at_a
            .distance(mapped(Vec2::new(-40.0, 260.0), &transform))
            < 1e-9
    );
    match &tack.target {
        TackTarget::Line { start, end, .. } => {
            assert!(start.distance(mapped(Vec2::new(-100.0, 40.0), &transform)) < 1e-9);
            assert!(end.distance(mapped(Vec2::new(80.0, 40.0), &transform)) < 1e-9);
        }
        other => panic!("tack target changed: {other:?}"),
    }
    let pleat = pattern.pleats.iter().find(|p| p.id == "pleat-1").unwrap();
    assert!(
        pleat
            .start
            .distance(mapped(Vec2::new(-80.0, 0.0), &transform))
            < 1e-9
    );
    assert!(
        pleat
            .end
            .distance(mapped(Vec2::new(-80.0, 400.0), &transform))
            < 1e-9
    );
    assert_eq!(piece_allowance(&pattern, "panel"), 10.0);
    assert_eq!(pattern.seam_allowances.len(), 2);

    // A tack whose piece is in the selection follows the piece instead of moving twice.
    let before_piece = pattern.clone();
    let both = vec![
        SelectionItem::Piece {
            piece: "panel".to_owned(),
        },
        SelectionItem::Pleat {
            pleat: "pleat-1".to_owned(),
        },
    ];
    transform_selection(&mut pattern, &both, &transform).expect("piece and pleat move");
    let after_pleat = pattern.pleats.iter().find(|p| p.id == "pleat-1").unwrap();
    let before_pleat = before_piece
        .pleats
        .iter()
        .find(|p| p.id == "pleat-1")
        .unwrap();
    // The pleat moved once with the piece: its position equals the source pleat mapped once more.
    let mapped_start = mapped(before_pleat.start, &transform);
    assert!(after_pleat.start.distance(mapped_start) < 1e-9);

    // An unknown id is an error and leaves the pattern unchanged.
    let snapshot = pattern.clone();
    assert!(transform_selection(
        &mut pattern,
        &[SelectionItem::Pin {
            pin: "no-such-pin".to_owned()
        }],
        &transform
    )
    .is_err());
    assert_eq!(pattern, snapshot);
}

#[test]
fn delete_selection_removes_pins_tacks_pleats_and_seam_allowances_as_one_edit() {
    let mut pattern = panel_with_attachments();
    let removed = delete_selection(
        &mut pattern,
        &[
            SelectionItem::Pin {
                pin: "pin-point".to_owned(),
            },
            SelectionItem::Tack {
                tack: "tack-line".to_owned(),
            },
            SelectionItem::Pleat {
                pleat: "pleat-1".to_owned(),
            },
            SelectionItem::SeamAllowance {
                piece: "panel".to_owned(),
            },
        ],
    )
    .expect("group delete applies");
    assert_eq!(removed, 4);
    pattern.validate().expect("pattern stays valid");
    assert!(!pattern.pins.iter().any(|p| p.id == "pin-point"));
    assert!(!pattern.tacks.iter().any(|t| t.id == "tack-line"));
    assert!(!pattern.pleats.iter().any(|p| p.id == "pleat-1"));
    assert!(pattern.seam_allowances.is_empty());
    // The seam-target pin from the template stays.
    assert!(pattern.pins.iter().any(|p| p.id == "pin-top-edge"));

    let before = pattern.clone();
    assert!(delete_selection(
        &mut pattern,
        &[SelectionItem::Tack {
            tack: "no-such-tack".to_owned()
        }]
    )
    .is_err());
    assert_eq!(pattern, before);
    let err = delete_selection(
        &mut pattern,
        &[SelectionItem::SeamAllowance {
            piece: "panel".to_owned(),
        }],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("no seam allowance rules"), "{err}");
    // A seam-target pin group is not moved by a transform.
    let seam_pin = SelectionItem::Pin {
        pin: "pin-top-edge".to_owned(),
    };
    let moved = transform_selection(
        &mut pattern,
        std::slice::from_ref(&seam_pin),
        &SelectionTransform {
            pivot: Vec2::new(0.0, 0.0),
            translation: Vec2::new(5.0, 5.0),
            rotation_deg: 0.0,
        },
    )
    .expect("seam pin transform is a no-op");
    assert_eq!(moved, 0);
    assert!(selection_item_anchor(&pattern, &seam_pin).is_none());
}

#[test]
fn tack_edge_target_targets_a_whole_edge_or_seam_and_meshes_as_a_line() {
    let mut pattern = create_pattern(TemplateKind::Drape, None);
    let tack = add_tack(
        &mut pattern,
        Tack {
            id: "tack-edge".to_owned(),
            name: "Tack to the edge".to_owned(),
            piece_a: "front".to_owned(),
            at_a: Vec2::new(-120.0, 300.0),
            target: TackTarget::Edge {
                piece: "back".to_owned(),
                segment: Some("left".to_owned()),
                seam: None,
            },
            release_step: None,
        },
    )
    .expect("edge tack added");
    pattern.validate().expect("edge tack validates");
    let (start, end) = tack_target_polyline(&pattern, &tack.target).expect("edge polyline");
    assert!(start.distance(Vec2::new(0.0, 500.0)) < 1e-9);
    assert!(end.distance(Vec2::new(0.0, 0.0)) < 1e-9);

    // Re-point the same tack at a whole seam line in one edit.
    set_tack_edge_target(&mut pattern, "tack-edge", "back", None, Some("top"))
        .expect("seam target set");
    pattern.validate().expect("seam target validates");
    let stored = pattern.tacks.iter().find(|t| t.id == "tack-edge").unwrap();
    assert_eq!(
        stored.target,
        TackTarget::Edge {
            piece: "back".to_owned(),
            segment: None,
            seam: Some("top".to_owned()),
        }
    );
    let (start, end) = tack_target_polyline(&pattern, &stored.target).expect("seam polyline");
    assert!(start.distance(Vec2::new(300.0, 500.0)) < 1e-9, "{start:?}");
    assert!(end.distance(Vec2::new(0.0, 500.0)) < 1e-9, "{end:?}");

    // Meshing resolves the edge target to a line between the end particles of the seam.
    let topology = build_topology(&pattern, &MeshConfig::default()).expect("topology");
    assert_eq!(topology.tack_pairs.len(), 1);
    match topology.tack_pairs[0].target {
        TackTargetPair::Line(b0, b1) => {
            let p0 = topology.pattern_positions_mm[b0];
            let p1 = topology.pattern_positions_mm[b1];
            assert!(p0.distance(Vec2::new(300.0, 500.0)) < 1.0, "{p0:?}");
            assert!(p1.distance(Vec2::new(0.0, 500.0)) < 1.0, "{p1:?}");
        }
        ref other => panic!("edge tack must mesh as a line target, got {other:?}"),
    }

    // Both or neither of segment and seam is rejected, and a bad edit changes nothing.
    for target in [
        TackTarget::Edge {
            piece: "back".to_owned(),
            segment: Some("left".to_owned()),
            seam: Some("top".to_owned()),
        },
        TackTarget::Edge {
            piece: "back".to_owned(),
            segment: None,
            seam: None,
        },
        TackTarget::Edge {
            piece: "back".to_owned(),
            segment: None,
            seam: Some("no-such-seam".to_owned()),
        },
        TackTarget::Edge {
            piece: "back".to_owned(),
            segment: Some("no-such-segment".to_owned()),
            seam: None,
        },
    ] {
        let before = pattern.clone();
        let mut bad = pattern.clone();
        bad.tacks[0].target = target;
        assert!(bad.validate().is_err());
        assert_eq!(pattern, before);
    }
    let before = pattern.clone();
    assert!(
        set_tack_edge_target(&mut pattern, "tack-edge", "back", Some("left"), Some("top")).is_err()
    );
    assert!(set_tack_edge_target(&mut pattern, "tack-edge", "back", None, Some("nope")).is_err());
    assert_eq!(pattern, before);

    // The new target survives a JSON round trip.
    let json = pattern.to_json().expect("json");
    assert!(json.contains("\"kind\": \"edge\""), "{json}");
    let restored = Pattern::from_json(&json).expect("round trip");
    assert_eq!(restored, pattern);
}

#[test]
fn manual_uv_decimation_and_remesh_keep_uvs_valid_and_report_distortion() {
    let pattern = create_pattern(TemplateKind::Panel, None);
    let result = simulate(
        &pattern,
        &SimConfig {
            steps: 5,
            spacing_mm: 45.0,
            ..SimConfig::default()
        },
    )
    .expect("simulate");
    let mut document = UvEditDocument::new("panel", &result);
    let edge = mesh_edges(&result)[0];
    assert!(document.mark_seam(&result, edge.0, edge.1).unwrap());
    let (layout, _) = document.clone().apply(&result).unwrap();
    assert!(document
        .move_island(0, 0.06, -0.02, layout.islands.len())
        .unwrap());
    let manual = document.exported_layout(&result).unwrap();
    let auto = compute_uv_layout(&result, muslin_core::UvMethod::SeamAware).unwrap();

    let target = result.triangles.len() / 2;
    let decimate = MeshProcessOptions {
        decimate_triangles: Some(target),
        remesh: RemeshMode::None,
        target_edge_mm: None,
    };
    let (processed, source_map) =
        process_manual_layout(&result, &manual, &decimate).expect("decimate manual UV");
    assert_eq!(processed.report.method, "qem_decimate");
    assert!(
        processed.triangles.len() <= target + 4,
        "tris {} target {target}",
        processed.triangles.len()
    );
    assert!(processed.triangles.len() < result.triangles.len());
    assert_eq!(processed.positions_m.len(), processed.uvs.len());
    assert_eq!(source_map.len(), processed.positions_m.len());
    assert!(source_map.iter().all(|&s| s < result.positions_m.len()));
    for uv in &processed.uvs {
        assert!(uv[0].is_finite() && uv[1].is_finite());
        assert!((0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]));
    }
    assert_eq!(processed.report.source_triangles, result.triangles.len());
    assert_eq!(processed.report.source_vertices, result.positions_m.len());
    assert_eq!(processed.report.output_triangles, processed.triangles.len());
    assert!(processed.report.after.uv_stretch_error_mean.is_finite());
    assert!(processed.report.after.uv_area_error_mean.is_finite());
    assert!(processed.report.before.uv_stretch_error_mean > 0.0);
    assert!(processed.report.area_ratio > 0.8 && processed.report.area_ratio < 1.2);

    // The decimated manual layout is not the automatic decimation of the automatic layout.
    let (auto_mesh, _) = process_manual_layout(&result, &auto, &decimate).expect("auto");
    let manual_sorted: Vec<(i64, i64)> = sorted_uvs(&processed.uvs);
    let auto_sorted: Vec<(i64, i64)> = sorted_uvs(&auto_mesh.uvs);
    assert_ne!(manual_sorted, auto_sorted);

    // Uniform remesh with the manual layout also works and reports distortion.
    let remesh = MeshProcessOptions {
        decimate_triangles: None,
        remesh: RemeshMode::Uniform,
        target_edge_mm: Some(50.0),
    };
    let (remeshed, map) =
        process_manual_layout(&result, &manual, &remesh).expect("remesh manual UV");
    assert_eq!(remeshed.report.method, "uniform_remesh");
    assert!(!remeshed.triangles.is_empty());
    assert_eq!(remeshed.positions_m.len(), remeshed.uvs.len());
    assert_eq!(map.len(), remeshed.positions_m.len());
    assert!(remeshed
        .uvs
        .iter()
        .all(|uv| (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1])));
    assert!(remeshed.report.after.uv_stretch_error_mean.is_finite());
    assert!(remeshed.report.after.uv_area_error_mean.is_finite());

    // The public exporters accept manual UV together with decimation and report the result.
    let obj_options = ObjOptions {
        uv_edit: Some(document.clone()),
        process: decimate.clone(),
        ..ObjOptions::default()
    };
    let obj = export_obj_with_options(&result, &obj_options).expect("OBJ manual + decimate");
    assert!(obj.contains("# uv source: manual UV edit (Pattern::uv_edit)"));
    let diagnostics = muslin_core::export_diagnostics(&result, &obj_options).expect("diagnostics");
    assert_eq!(diagnostics.mesh.method, "qem_decimate");
    assert!(diagnostics.mesh.output_triangles <= target + 4);
    assert!(diagnostics.mesh.after.uv_stretch_error_mean.is_finite());
    let gltf_options = GltfOptions {
        uv_edit: Some(document),
        process: decimate,
        ..GltfOptions::default()
    };
    let gltf = export_gltf_string(&result, &gltf_options).expect("glTF manual + decimate");
    assert!(gltf.contains("TEXCOORD_0"));
}

fn sorted_uvs(uvs: &[[f64; 2]]) -> Vec<(i64, i64)> {
    let mut out: Vec<(i64, i64)> = uvs
        .iter()
        .map(|uv| ((uv[0] * 1e5).round() as i64, (uv[1] * 1e5).round() as i64))
        .collect();
    out.sort_unstable();
    out
}

#[test]
fn selection_anchor_helper_returns_handle_positions() {
    let pattern = panel_with_attachments();
    let pin = SelectionItem::Pin {
        pin: "pin-point".to_owned(),
    };
    assert_eq!(
        selection_item_anchor(&pattern, &pin),
        Some(Vec2::new(20.0, 120.0))
    );
    let tack = SelectionItem::Tack {
        tack: "tack-line".to_owned(),
    };
    assert_eq!(
        selection_item_anchor(&pattern, &tack),
        Some(Vec2::new(-40.0, 260.0))
    );
    let pleat = SelectionItem::Pleat {
        pleat: "pleat-1".to_owned(),
    };
    let anchor = selection_item_anchor(&pattern, &pleat).expect("pleat anchor");
    assert!(anchor.distance(Vec2::new(-80.0, 200.0)) < 1e-9);
    assert_eq!(
        selection_item_anchor(
            &pattern,
            &SelectionItem::SeamAllowance {
                piece: "panel".to_owned()
            }
        ),
        None
    );
    assert_eq!(
        selection_item_anchor(
            &pattern,
            &SelectionItem::Pin {
                pin: "missing".to_owned()
            }
        ),
        None
    );
}
