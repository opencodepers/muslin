//! Seam ease and gather must change stitch distribution, not just record intent.
//!
//! The test lengthens one seam of the T-shirt so seam A and seam B differ, meshes the
//! pattern with each absorber choice, prints stitch counts and spacing per seam, checks
//! that ease and gather pair different particles, checks that a short simulation moves the
//! cloth differently, and checks that the choice and the resulting stitches survive a
//! save and open round trip.

use muslin_core::edit::PointField;
use muslin_core::pattern::SeamEase;
use muslin_core::sim::{simulate, SimConfig};
use muslin_core::{
    build_topology, create_pattern, edit, MeshConfig, Pattern, SeamLengthReport, TemplateKind,
};

fn mismatched_tshirt() -> Pattern {
    let mut pattern = create_pattern(TemplateKind::Tshirt, None);
    let relation = pattern.sewing[0].clone();
    let piece_index = pattern
        .pieces
        .iter()
        .position(|piece| piece.id == relation.b.piece)
        .unwrap();
    let segment_id = pattern.pieces[piece_index]
        .seam_lines
        .iter()
        .find(|seam| seam.id == relation.b.seam)
        .and_then(|seam| seam.segment_ids.first().cloned())
        .unwrap();
    let segment_index = pattern.pieces[piece_index]
        .outline
        .segment_index(&segment_id)
        .unwrap();
    let end = pattern.pieces[piece_index].outline.segments[segment_index]
        .geometry
        .to();
    edit::set_outline_point(
        &mut pattern,
        &relation.b.piece,
        Some(&segment_id),
        PointField::To,
        muslin_core::math::Vec2::new(end.x + 60.0, end.y + 60.0),
    )
    .unwrap();
    pattern
}

fn report_line(
    label: &str,
    report: &SeamLengthReport,
    topology: &muslin_core::ClothTopology,
) -> String {
    let sewing = topology
        .sewing_reports
        .iter()
        .find(|item| item.id == report.id)
        .unwrap();
    format!(
        "{label:14} seams A {:.1} mm / B {:.1} mm | stitches {:2} | A spacing min/mean/max {:.2}/{:.2}/{:.2} mm | B spacing min/mean/max {:.2}/{:.2}/{:.2} mm",
        sewing.length_a_mm,
        sewing.length_b_mm,
        sewing.stitch_constraints,
        sewing.spacing_a_min_mm,
        sewing.spacing_a_mean_mm,
        sewing.spacing_a_max_mm,
        sewing.spacing_b_min_mm,
        sewing.spacing_b_mean_mm,
        sewing.spacing_b_max_mm,
    )
}

#[test]
fn seam_ease_and_gather_change_distribution_and_survive_save_open() {
    let base = mismatched_tshirt();
    let lengths = muslin_core::seam_length_report(&base, 15.0);
    let relation_index = base
        .sewing
        .iter()
        .position(|item| item.id == lengths[0].id)
        .unwrap();
    let mesh = MeshConfig {
        spacing_mm: 20.0,
        flatten_tolerance_mm: 0.2,
    };
    let mut rows = Vec::new();
    let mut topologies = Vec::new();
    for (label, ease) in [
        ("none (legacy)", None),
        ("A ease", Some(SeamEase::AEase)),
        ("A gather", Some(SeamEase::AGather)),
        ("B ease", Some(SeamEase::BEase)),
        ("B gather", Some(SeamEase::BGather)),
    ] {
        let mut pattern = base.clone();
        pattern.sewing[relation_index].ease = ease;
        let topology = build_topology(&pattern, &mesh).unwrap();
        rows.push(report_line(label, &lengths[0], &topology));
        topologies.push(topology);
    }
    for row in &rows {
        println!("{row}");
    }
    let sets: Vec<std::collections::BTreeSet<[usize; 2]>> = topologies
        .iter()
        .map(|topo| topo.stitch_pairs.iter().copied().collect())
        .collect();
    let plain = &sets[0];
    let a_ease = &sets[1];
    let a_gather = &sets[2];
    let b_ease = &sets[3];
    let b_gather = &sets[4];
    assert_ne!(plain, a_ease, "ease on A must change who is stitched");
    assert_ne!(a_ease, a_gather, "ease and gather must differ");
    assert_ne!(a_ease, b_ease, "which side absorbs must matter");
    assert_ne!(a_gather, b_gather, "which side gathers must matter");
    // The absorbing seam gets bunched by gather and stays even under ease.
    let e = &topologies[1].sewing_reports[relation_index];
    let g = &topologies[2].sewing_reports[relation_index];
    assert_eq!(e.ease, Some(SeamEase::AEase));
    assert_eq!(g.ease, Some(SeamEase::AGather));
    assert!(
        (g.spacing_a_max_mm - g.spacing_a_min_mm) > (e.spacing_a_max_mm - e.spacing_a_min_mm),
        "gather must bunch A more than ease: ease span {:.3}-{:.3}, gather span {:.3}-{:.3}",
        e.spacing_a_min_mm,
        e.spacing_a_max_mm,
        g.spacing_a_min_mm,
        g.spacing_a_max_mm
    );

    // A short simulation moves the cloth differently for ease and gather.
    let config = SimConfig {
        steps: 16,
        spacing_mm: 40.0,
        iterations: 6,
        avatar: true,
        ..SimConfig::default()
    };
    let mut eased = base.clone();
    eased.sewing[relation_index].ease = Some(SeamEase::AEase);
    let mut gathered = base.clone();
    gathered.sewing[relation_index].ease = Some(SeamEase::AGather);
    let ease_result = simulate(&eased, &config).unwrap();
    let gather_result = simulate(&gathered, &config).unwrap();
    let max_delta = ease_result
        .positions_m
        .iter()
        .zip(&gather_result.positions_m)
        .map(|(a, b)| a.distance(*b))
        .fold(0.0f64, f64::max);
    println!(
        "final pose max delta ease vs gather: {:.6} mm",
        max_delta * 1000.0
    );
    assert!(
        max_delta > 1e-6,
        "ease and gather must produce different final cloth positions"
    );

    // Save and open keeps the absorber choice and the exact stitch pairs and spacing.
    let saved = serde_json::to_string(&gathered).unwrap();
    let reopened: Pattern = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        reopened.sewing[relation_index].ease,
        Some(SeamEase::AGather)
    );
    let reopened_topology = build_topology(&reopened, &mesh).unwrap();
    assert_eq!(reopened_topology.stitch_pairs, topologies[2].stitch_pairs);
    assert_eq!(
        reopened_topology.sewing_reports, topologies[2].sewing_reports,
        "stitch counts, spacing and reports must be stable across save/open"
    );
}
