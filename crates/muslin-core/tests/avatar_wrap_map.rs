use muslin_core::templates::{create_pattern, TemplateKind};
use muslin_core::{avatar_wrap_map, simulate_with_frames, BodyPose, BodySize, SimConfig};

fn tshirt_config() -> SimConfig {
    SimConfig {
        avatar: true,
        steps: 2,
        substeps: 1,
        iterations: 2,
        spacing_mm: 40.0,
        ..SimConfig::default()
    }
}

#[test]
fn avatar_wrap_map_matches_desktop_drape_initial_frame_and_errors() {
    let pattern = create_pattern(TemplateKind::Tshirt, None);
    let config = tshirt_config();
    let map = avatar_wrap_map(&pattern, &config).expect("T-shirt maps on the avatar");
    assert!(map.positions_m.len() > 100);
    assert_eq!(map.positions_m.len(), map.pattern_positions_mm.len());
    assert!(!map.triangles.is_empty());
    assert_eq!(map.pieces.len(), pattern.pieces.len());
    assert!(map.layer_spacing_m > 0.0);

    // Desktop drape uses the same wrap placement for frame 0 (initial layout).
    let result = simulate_with_frames(&pattern, &config, 1, |_| {}).expect("drape runs");
    let initial = &result.frames[0];
    assert_eq!(initial.step, 0);
    assert_eq!(initial.positions_m.len(), map.positions_m.len());
    for (a, b) in initial.positions_m.iter().zip(map.positions_m.iter()) {
        assert!(
            (*a - *b).length() < 1e-12,
            "wrap position differs from desktop initial layout"
        );
    }
    let result_tris: Vec<[u32; 3]> = result.triangles.to_vec();
    assert_eq!(result_tris, map.triangles);

    // Body size and pose change the mapping with the same core numbers.
    let large = avatar_wrap_map(
        &pattern,
        &SimConfig {
            body_size: BodySize::Large,
            body_pose: BodyPose::TPose,
            ..tshirt_config()
        },
    )
    .unwrap();
    assert_ne!(large.positions_m, map.positions_m);

    // No body piece (only sleeves) -> same core error wording as desktop.
    let mut sleeves_only = pattern.clone();
    sleeves_only.pieces.retain(|p| p.id.starts_with("sleeve"));
    sleeves_only.sewing.clear();
    sleeves_only.pins.clear();
    sleeves_only.tacks.clear();
    sleeves_only.trims.clear();
    sleeves_only.buttonholes.clear();
    let err = avatar_wrap_map(&sleeves_only, &config)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("avatar layout needs at least one body piece"),
        "{err}"
    );

    // A body piece smaller than 1 mm -> same core error wording as desktop.
    let mut tiny_pattern = pattern.clone();
    tiny_pattern.pieces.retain(|p| p.id == "front");
    tiny_pattern.sewing.clear();
    tiny_pattern.pins.clear();
    tiny_pattern.tacks.clear();
    tiny_pattern.trims.clear();
    tiny_pattern.buttonholes.clear();
    let piece = &mut tiny_pattern.pieces[0];
    piece.id = "body".to_owned();
    let scale_point = |v: &mut muslin_core::math::Vec2| {
        v.x *= 0.0001;
        v.y *= 0.0001;
    };
    scale_point(&mut piece.outline.start);
    for segment in &mut piece.outline.segments {
        match &mut segment.geometry {
            muslin_core::pattern::SegmentGeometry::Line { to } => scale_point(to),
            muslin_core::pattern::SegmentGeometry::Cubic { c1, c2, to } => {
                scale_point(c1);
                scale_point(c2);
                scale_point(to);
            }
        }
    }
    let err = match avatar_wrap_map(&tiny_pattern, &config) {
        Ok(map) => panic!(
            "tiny body should not map, got {} particles",
            map.positions_m.len()
        ),
        Err(e) => e.to_string(),
    };
    assert!(
        err.contains("avatar layout needs a body piece larger than 1 mm")
            || err.contains("avatar layout needs at least one body piece"),
        "{err}"
    );
}
