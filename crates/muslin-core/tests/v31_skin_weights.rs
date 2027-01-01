use muslin_core::gltf::{export_glb_bytes, GltfOptions};
use muslin_core::math::Vec3;
use muslin_core::templates::{create_pattern, TemplateKind};
use muslin_core::{
    auto_skin_weights, generate_rig, paint_skin_weights, reset_skin_weights, simulate,
    skin_displacement, skin_pose_positions, RigData, SimConfig, SKIN_FALLOFFS,
};

fn rigged_result() -> muslin_core::SimulationResult {
    let pattern = create_pattern(TemplateKind::Tshirt, None);
    let config = SimConfig {
        steps: 6,
        spacing_mm: 80.0,
        iterations: 2,
        rig_animation: true,
        avatar: true,
        ..SimConfig::default()
    };
    let result = simulate(&pattern, &config).expect("simulate");
    assert!(result.rig.is_some(), "rig animation run creates a rig");
    result
}

fn nearest_vertex(positions: &[Vec3], target: Vec3) -> usize {
    positions
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.distance(target).total_cmp(&b.distance(target)))
        .map(|(index, _)| index)
        .unwrap()
}

fn joint_weight(rig: &RigData, vertex: usize, joint: usize) -> f32 {
    rig.vertex_joints[vertex]
        .iter()
        .zip(rig.vertex_weights[vertex].iter())
        .filter(|(j, _)| **j as usize == joint)
        .map(|(_, w)| *w)
        .sum()
}

fn weights_equal(a: &RigData, b: &RigData) -> bool {
    a.vertex_joints == b.vertex_joints && a.vertex_weights == b.vertex_weights
}

#[test]
fn skin_paint_falloff_normalizes_weights_and_moves_deformed_vertices() {
    let result = rigged_result();
    let mut rig = result.rig.clone().unwrap_or_else(|| generate_rig(&result));
    let positions = &result.positions_m;
    let vertex_count = positions.len();
    assert_eq!(rig.vertex_joints.len(), vertex_count);
    rig.validate(vertex_count).expect("generated rig is valid");
    let original = rig.clone();

    // Pick a limb joint whose nearest cloth vertex still has a low weight for that joint, so the
    // paint gesture has a clear, measurable before and after.
    let mut pick: Option<(usize, usize, f32)> = None;
    for (joint, j) in rig.joints.iter().enumerate() {
        if j.parent.is_none() {
            continue;
        }
        let rest = j.rest_position_m;
        let vertex = nearest_vertex(positions, Vec3::new(rest[0], rest[1], rest[2]));
        let weight = joint_weight(&rig, vertex, joint);
        if weight > 0.02 && weight < 0.75 {
            pick = Some((joint, vertex, weight));
            if j.name == "left_upper_arm" {
                break;
            }
        }
    }
    let (joint, painted_vertex, weight_before) =
        pick.expect("a limb joint with a partly weighted vertex");
    let joint_name = rig.joints[joint].name.clone();
    let center = positions[painted_vertex];
    let center_m = [center.x, center.y, center.z];

    // Deformed view before painting: rotate the joint 45 degrees about Z.
    let posed_before =
        skin_pose_positions(&rig, positions, &joint_name, [0.0, 0.0, 1.0], 45.0).unwrap();
    let (moved_before, max_before) = skin_displacement(positions, &posed_before);
    assert!(moved_before > 0, "rotating a joint moves skinned vertices");
    assert!(max_before > 1e-4);

    let radius = 0.12;
    let report = paint_skin_weights(
        &mut rig,
        positions,
        &joint_name,
        center_m,
        radius,
        0.7,
        "smooth",
    )
    .expect("paint weights");
    assert_eq!(report.joint_index, joint);
    assert_eq!(report.joint_name, joint_name);
    assert_eq!(report.falloff, "smooth");
    assert!(report.affected_vertices > 0, "paint touches vertices");
    assert!(
        report.max_weight_delta > 0.05,
        "max delta {}",
        report.max_weight_delta
    );
    assert!(report.mean_weight_delta > 0.0);
    assert!(report.weighted_vertices >= report.affected_vertices);
    assert!((report.weight_sum_min - 1.0).abs() < 0.01);
    assert!((report.weight_sum_max - 1.0).abs() < 0.01);
    rig.validate(vertex_count).expect("painted rig validates");
    let weight_after = joint_weight(&rig, painted_vertex, joint);
    assert!(
        weight_after > weight_before + 0.1,
        "painted vertex weight {weight_before} -> {weight_after}"
    );
    // Every vertex still has four non-negative normalized weights.
    for weights in &rig.vertex_weights {
        assert!(weights.iter().all(|w| w.is_finite() && *w >= 0.0));
        let sum: f32 = weights.iter().sum();
        assert!((sum - 1.0).abs() < 0.01, "weight sum {sum}");
    }
    // A vertex far outside the brush radius is unchanged.
    let far = positions
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.distance(center).total_cmp(&b.distance(center)))
        .map(|(index, _)| index)
        .unwrap();
    assert!(positions[far].distance(center) > radius);
    assert_eq!(rig.vertex_joints[far], original.vertex_joints[far]);
    assert_eq!(rig.vertex_weights[far], original.vertex_weights[far]);
    // Falloff: the centre vertex gets the full brush amount, vertices near the edge get less.
    let near_edge = positions
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            let d = p.distance(center);
            d > radius * 0.75 && d <= radius
        })
        .min_by(|(_, a), (_, b)| a.distance(center).total_cmp(&b.distance(center)))
        .map(|(index, _)| index);
    if let Some(edge) = near_edge {
        let edge_before = joint_weight(&original, edge, joint);
        let edge_after = joint_weight(&rig, edge, joint);
        let edge_delta = edge_after - edge_before;
        let center_delta = weight_after - weight_before;
        assert!(edge_delta > 0.0);
        assert!(
            center_delta > edge_delta,
            "smooth falloff: centre {center_delta} > edge {edge_delta}"
        );
    }

    // Deformed view after painting: the same joint rotation moves the painted vertex more.
    let posed_after =
        skin_pose_positions(&rig, positions, &joint_name, [0.0, 0.0, 1.0], 45.0).unwrap();
    let (moved_after, max_after) = skin_displacement(positions, &posed_after);
    assert!(moved_after > 0 && max_after > 0.0);
    let vertex_move_before = positions[painted_vertex].distance(posed_before[painted_vertex]);
    let vertex_move_after = positions[painted_vertex].distance(posed_after[painted_vertex]);
    assert!(
        vertex_move_after > vertex_move_before + 1e-5,
        "painted vertex moves {vertex_move_before} -> {vertex_move_after} under the same pose"
    );
    assert!(max_after >= max_before - 1e-9);

    // Reset restores the generated weights exactly.
    let reset = reset_skin_weights(&mut rig, positions).expect("reset weights");
    assert_eq!(reset.affected_vertices, report.affected_vertices);
    assert!(reset.max_weight_delta > 0.0);
    let (auto_joints, auto_weights) = auto_skin_weights(&rig.joints, positions);
    assert_eq!(rig.vertex_joints, auto_joints);
    assert_eq!(rig.vertex_weights, auto_weights);
    assert!(
        weights_equal(&rig, &original),
        "reset returns the generated skin"
    );
    rig.validate(vertex_count).unwrap();

    // Linear and constant falloff are accepted; unknown names and bad inputs are refused.
    for falloff in SKIN_FALLOFFS {
        let mut probe = original.clone();
        let r = paint_skin_weights(
            &mut probe,
            positions,
            &joint_name,
            center_m,
            0.1,
            1.0,
            falloff,
        )
        .unwrap();
        assert_eq!(r.falloff, falloff);
        probe.validate(vertex_count).unwrap();
    }
    let mut probe = original.clone();
    assert!(paint_skin_weights(
        &mut probe,
        positions,
        "left_upper_arm",
        center_m,
        0.1,
        0.5,
        "cubic"
    )
    .is_err());
    assert!(paint_skin_weights(
        &mut probe,
        positions,
        "left_upper_arm",
        center_m,
        0.0,
        0.5,
        "smooth"
    )
    .is_err());
    assert!(paint_skin_weights(
        &mut probe,
        positions,
        "left_upper_arm",
        center_m,
        0.1,
        1.5,
        "smooth"
    )
    .is_err());
    assert!(paint_skin_weights(
        &mut probe,
        positions,
        "no_such_joint",
        center_m,
        0.1,
        0.5,
        "smooth"
    )
    .is_err());
    assert!(
        weights_equal(&probe, &original),
        "refused paints do not change weights"
    );
}

#[test]
fn painted_weights_are_written_to_glb_skin_attributes() {
    let result = rigged_result();
    let mut rig = result.rig.clone().unwrap_or_else(|| generate_rig(&result));
    let positions = &result.positions_m;
    let joint = rig
        .joints
        .iter()
        .position(|j| j.name == "spine")
        .expect("spine joint");
    let rest = rig.joints[joint].rest_position_m;
    let vertex = nearest_vertex(positions, Vec3::new(rest[0], rest[1], rest[2]));
    let center = positions[vertex];
    let report = paint_skin_weights(
        &mut rig,
        positions,
        "spine",
        [center.x, center.y, center.z],
        0.15,
        0.8,
        "smooth",
    )
    .unwrap();
    assert!(report.affected_vertices > 0);
    let mut painted = result.clone();
    painted.rig = Some(rig.clone());

    let options = GltfOptions {
        include_animation: true,
        ..GltfOptions::default()
    };
    let glb = export_glb_bytes(&painted, &options).unwrap();
    assert_eq!(&glb[0..4], b"glTF");
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let json: serde_json::Value =
        serde_json::from_slice(&glb[20..20 + json_len]).expect("GLB JSON chunk");
    let bin_start = 20 + json_len + 8;
    let bin = &glb[bin_start..];

    let attributes = &json["meshes"][0]["primitives"][0]["attributes"];
    let joint_accessor = attributes["JOINTS_0"].as_u64().expect("JOINTS_0") as usize;
    let weight_accessor = attributes["WEIGHTS_0"].as_u64().expect("WEIGHTS_0") as usize;
    let joints = &json["accessors"][joint_accessor];
    let weights = &json["accessors"][weight_accessor];
    assert_eq!(joints["componentType"], 5123);
    assert_eq!(weights["componentType"], 5126);
    assert_eq!(joints["count"].as_u64().unwrap() as usize, positions.len());
    assert_eq!(weights["count"].as_u64().unwrap() as usize, positions.len());
    let weight_view = &json["bufferViews"][weights["bufferView"].as_u64().unwrap() as usize];
    let weight_offset = weight_view["byteOffset"].as_u64().unwrap_or(0) as usize
        + weights["byteOffset"].as_u64().unwrap_or(0) as usize;
    let joint_view = &json["bufferViews"][joints["bufferView"].as_u64().unwrap() as usize];
    let joint_offset = joint_view["byteOffset"].as_u64().unwrap_or(0) as usize
        + joints["byteOffset"].as_u64().unwrap_or(0) as usize;

    for (index, expected) in rig.vertex_weights.iter().enumerate() {
        for (slot, &w) in expected.iter().enumerate() {
            let at = weight_offset + (index * 4 + slot) * 4;
            let actual = f32::from_le_bytes(bin[at..at + 4].try_into().unwrap());
            assert!(
                (actual - w).abs() < 1e-6,
                "vertex {index} slot {slot}: {actual} vs {w}"
            );
        }
        for (slot, &j) in rig.vertex_joints[index].iter().enumerate() {
            let at = joint_offset + (index * 4 + slot) * 2;
            let actual = u16::from_le_bytes(bin[at..at + 2].try_into().unwrap());
            assert_eq!(actual, j, "vertex {index} joint slot {slot}");
        }
    }
    // The rig JSON (serde) keeps the painted weights as well.
    let text = serde_json::to_string(&rig).unwrap();
    let back: RigData = serde_json::from_str(&text).unwrap();
    assert_eq!(back.vertex_weights, rig.vertex_weights);
    assert_eq!(back.vertex_joints, rig.vertex_joints);
    back.validate(positions.len()).unwrap();
}
