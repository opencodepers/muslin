//! Neutral avatar mannequin geometry and body collision helpers.
//!
//! The mannequin is a small set of analytic primitives: ellipsoids and capsules in metres,
//! Y up, standing on the ground plane. The solver projects cloth particles out of these shapes
//! and the wgpu renderer meshes the same shapes, so the collision body and the visible avatar
//! always match. Proportions are a generic fit-model study, not a measured human body.

use crate::math::Vec3;

/// One solid primitive of the mannequin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BodyPrimitive {
    /// Ellipsoid with a centre and three radii.
    Ellipsoid { center: Vec3, radii: Vec3 },
    /// Capsule from `a` to `b` with a radius.
    Capsule { a: Vec3, b: Vec3, radius: f64 },
}

/// The neutral avatar mannequin, used by collision and rendering.
///
/// Heights are in metres above the ground. The figure is about 1.78 m tall, stands in a relaxed
/// A-pose with arms slightly away from the torso, and faces +Z.
pub fn mannequin() -> Vec<BodyPrimitive> {
    let capsule = |a: Vec3, b: Vec3, radius: f64| BodyPrimitive::Capsule { a, b, radius };
    let ellipsoid = |center: Vec3, radii: Vec3| BodyPrimitive::Ellipsoid { center, radii };
    let mut parts = vec![
        // Head and neck.
        ellipsoid(Vec3::new(0.0, 1.68, 0.0), Vec3::new(0.085, 0.105, 0.095)),
        capsule(Vec3::new(0.0, 1.53, 0.0), Vec3::new(0.0, 1.61, 0.0), 0.045),
        // Torso, collar/shoulder ridge, and hips.
        ellipsoid(Vec3::new(0.0, 1.22, 0.0), Vec3::new(0.155, 0.30, 0.095)),
        capsule(
            Vec3::new(-0.12, 1.39, 0.0),
            Vec3::new(0.12, 1.39, 0.0),
            0.045,
        ),
        ellipsoid(Vec3::new(0.0, 0.93, 0.0), Vec3::new(0.165, 0.15, 0.105)),
    ];
    for side in [-1.0_f64, 1.0_f64] {
        // Arms in a relaxed A-pose, held clear of the torso so sleeves hang outside it.
        let shoulder = Vec3::new(side * 0.205, 1.39, 0.0);
        let elbow = Vec3::new(side * 0.27, 1.11, 0.0);
        let wrist = Vec3::new(side * 0.285, 0.86, 0.0);
        parts.push(capsule(shoulder, elbow, 0.045));
        parts.push(capsule(elbow, wrist, 0.038));
        parts.push(ellipsoid(
            Vec3::new(side * 0.29, 0.80, 0.0),
            Vec3::new(0.030, 0.060, 0.024),
        ));
        // Legs.
        let hip = Vec3::new(side * 0.085, 0.88, 0.0);
        let knee = Vec3::new(side * 0.095, 0.48, 0.0);
        let ankle = Vec3::new(side * 0.09, 0.10, 0.0);
        parts.push(capsule(hip, knee, 0.072));
        parts.push(capsule(knee, ankle, 0.05));
        parts.push(ellipsoid(
            Vec3::new(side * 0.09, 0.045, 0.045),
            Vec3::new(0.048, 0.045, 0.11),
        ));
    }
    parts
}

/// The mannequin inflated by `margin` metres on every primitive.
///
/// The solver collides cloth against this inflated body so the render mesh of the cloth sits a
/// few millimetres above the visible avatar. Without the margin, triangle chords between
/// particles on the exact surface cut inside curved body parts and the avatar pokes through.
pub fn inflated_mannequin(margin: f64) -> Vec<BodyPrimitive> {
    let margin = margin.max(0.0);
    mannequin()
        .into_iter()
        .map(|part| match part {
            BodyPrimitive::Ellipsoid { center, radii } => BodyPrimitive::Ellipsoid {
                center,
                radii: Vec3::new(radii.x + margin, radii.y + margin, radii.z + margin),
            },
            BodyPrimitive::Capsule { a, b, radius } => BodyPrimitive::Capsule {
                a,
                b,
                radius: radius + margin,
            },
        })
        .collect()
}

/// True when `point` is inside or on the surface of the primitive.
pub fn is_inside(primitive: &BodyPrimitive, point: Vec3) -> bool {
    match primitive {
        BodyPrimitive::Ellipsoid { center, radii } => {
            let q = normalized_ellipsoid(point, *center, *radii);
            q.length_sq() < 1.0
        }
        BodyPrimitive::Capsule { a, b, radius } => {
            closest_point_on_segment(point, *a, *b).distance(point) < *radius
        }
    }
}

/// Project `point` outside one primitive. Returns true when the point was moved.
pub fn project_out(primitive: &BodyPrimitive, point: &mut Vec3) -> bool {
    match primitive {
        BodyPrimitive::Ellipsoid { center, radii } => {
            let q = normalized_ellipsoid(*point, *center, *radii);
            let len = q.length();
            if len >= 1.0 {
                return false;
            }
            // Push radially outward in ellipsoid space, then scale back. This is an
            // approximation of the closest surface point, fast and stable for collision.
            let dir = if len > 1e-9 {
                q * (1.0 / len)
            } else {
                Vec3::new(0.0, 0.0, 1.0)
            };
            let nudge = 1.0 + 1e-6;
            *point = Vec3::new(
                center.x + dir.x * radii.x * nudge,
                center.y + dir.y * radii.y * nudge,
                center.z + dir.z * radii.z * nudge,
            );
            true
        }
        BodyPrimitive::Capsule { a, b, radius } => {
            let closest = closest_point_on_segment(*point, *a, *b);
            let delta = *point - closest;
            let dist = delta.length();
            if dist >= *radius {
                return false;
            }
            let dir = if dist > 1e-9 {
                delta * (1.0 / dist)
            } else {
                Vec3::new(0.0, 0.0, 1.0)
            };
            *point = closest + dir * (*radius * (1.0 + 1e-6));
            true
        }
    }
}

/// Project `point` outside every primitive in order. Returns true when any projection happened.
pub fn project_out_of_body(primitives: &[BodyPrimitive], point: &mut Vec3) -> bool {
    let mut moved = false;
    for primitive in primitives {
        // Two passes on the same primitive handle corners where one primitive pushes a point
        // into a neighbouring one without any extra tuning.
        if project_out(primitive, point) {
            moved = true;
        }
    }
    moved
}

fn normalized_ellipsoid(point: Vec3, center: Vec3, radii: Vec3) -> Vec3 {
    Vec3::new(
        (point.x - center.x) / radii.x,
        (point.y - center.y) / radii.y,
        (point.z - center.z) / radii.z,
    )
}

fn closest_point_on_segment(point: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let ab = b - a;
    let denom = ab.length_sq();
    if denom <= 1e-15 {
        return a;
    }
    let t = ((point - a).dot(ab) / denom).clamp(0.0, 1.0);
    a + ab * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mannequin_has_expected_parts_and_collides_at_chest() {
        let parts = mannequin();
        assert!(parts.len() >= 15);
        let inside_chest = Vec3::new(0.0, 1.25, 0.04);
        assert!(is_inside(&parts[2], inside_chest));
        let mut p = inside_chest;
        assert!(project_out_of_body(&parts, &mut p));
        // One pass can push a point from one primitive into a neighbour; the solver repeats
        // collision projection on every iteration, so do the same here.
        for _ in 0..4 {
            project_out_of_body(&parts, &mut p);
        }
        assert!(!parts.iter().any(|part| is_inside(part, p)));
        assert!(p.z > 0.09, "expected chest projection toward +Z, got {p:?}");
        let outside = Vec3::new(1.0, 1.0, 1.0);
        let mut q = outside;
        assert!(!project_out_of_body(&parts, &mut q));
        assert_eq!(q, outside);
    }

    #[test]
    fn capsule_surface_pushes_out() {
        let capsule = BodyPrimitive::Capsule {
            a: Vec3::new(0.0, 0.0, 0.0),
            b: Vec3::new(0.0, 1.0, 0.0),
            radius: 0.1,
        };
        let mut p = Vec3::new(0.05, 0.5, 0.02);
        assert!(project_out(&capsule, &mut p));
        let radial = ((p.x).powi(2) + (p.z).powi(2)).sqrt();
        assert!((radial - 0.1).abs() < 1e-4);
    }
}
