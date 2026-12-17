//! 2D polygon and polyline helpers used by validation, meshing, and sewing.

use crate::math::Vec2;

/// Remove consecutive duplicate points and a repeated closing point.
pub fn clean_ring(points: &[Vec2]) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = Vec::with_capacity(points.len());
    for &p in points {
        if out.last().is_none_or(|last| last.distance(p) > 1e-9) {
            out.push(p);
        }
    }
    while out.len() > 1 && out.first().unwrap().distance(*out.last().unwrap()) <= 1e-9 {
        out.pop();
    }
    out
}

/// Signed polygon area in square millimetres. Positive for counter-clockwise input.
pub fn signed_area(poly: &[Vec2]) -> f64 {
    if poly.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        sum += a.x * b.y - b.x * a.y;
    }
    sum * 0.5
}

/// Unsigned polygon area.
pub fn polygon_area(poly: &[Vec2]) -> f64 {
    signed_area(poly).abs()
}

/// Area centroid of a polygon. Falls back to the vertex average for degenerate polygons.
pub fn polygon_centroid(poly: &[Vec2]) -> Vec2 {
    let a = signed_area(poly);
    if a.abs() < 1e-12 {
        if poly.is_empty() {
            return Vec2::zero();
        }
        let sum = poly.iter().fold(Vec2::zero(), |acc, p| acc + *p);
        return sum * (1.0 / poly.len() as f64);
    }
    let mut cx = 0.0;
    let mut cy = 0.0;
    for i in 0..poly.len() {
        let p = poly[i];
        let q = poly[(i + 1) % poly.len()];
        let cross = p.x * q.y - q.x * p.y;
        cx += (p.x + q.x) * cross;
        cy += (p.y + q.y) * cross;
    }
    Vec2::new(cx / (6.0 * a), cy / (6.0 * a))
}

/// True when `p` is inside `poly` by the even-odd ray-casting rule.
///
/// This is intended for points that are not on the boundary.
pub fn point_in_polygon(p: Vec2, poly: &[Vec2]) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let a = poly[i];
        let b = poly[j];
        if (a.y > p.y) != (b.y > p.y) {
            let x_cross = a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if p.x < x_cross {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// Distance from a point to a line segment.
pub fn distance_point_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq <= 1e-18 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// Minimum distance from a point to any edge of a polygon.
pub fn distance_point_to_polygon(p: Vec2, poly: &[Vec2]) -> f64 {
    if poly.is_empty() {
        return f64::INFINITY;
    }
    let mut best = f64::INFINITY;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        best = best.min(distance_point_to_segment(p, a, b));
    }
    best
}

/// Total length of an open polyline.
pub fn polyline_length(poly: &[Vec2]) -> f64 {
    poly.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// Point at a given arc length along an open polyline. The distance is clamped to the polyline.
pub fn sample_polyline(poly: &[Vec2], distance: f64) -> Vec2 {
    if poly.is_empty() {
        return Vec2::zero();
    }
    if poly.len() == 1 || distance <= 0.0 {
        return poly[0];
    }
    let mut remaining = distance;
    for w in poly.windows(2) {
        let seg = w[0].distance(w[1]);
        if remaining <= seg || seg <= 1e-15 {
            if seg <= 1e-15 {
                continue;
            }
            return w[0].lerp(w[1], (remaining / seg).clamp(0.0, 1.0));
        }
        remaining -= seg;
    }
    *poly.last().unwrap()
}

fn orientation(a: Vec2, b: Vec2, c: Vec2) -> f64 {
    (b - a).cross(c - a)
}

fn on_segment(a: Vec2, b: Vec2, p: Vec2) -> bool {
    let eps = 1e-9;
    p.x >= a.x.min(b.x) - eps
        && p.x <= a.x.max(b.x) + eps
        && p.y >= a.y.min(b.y) - eps
        && p.y <= a.y.max(b.y) + eps
}

fn segments_intersect(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
    let eps = 1e-9;
    let o1 = orientation(a, b, c);
    let o2 = orientation(a, b, d);
    let o3 = orientation(c, d, a);
    let o4 = orientation(c, d, b);

    let proper = ((o1 > eps && o2 < -eps) || (o1 < -eps && o2 > eps))
        && ((o3 > eps && o4 < -eps) || (o3 < -eps && o4 > eps));
    if proper {
        return true;
    }
    if o1.abs() <= eps && on_segment(a, b, c) {
        return true;
    }
    if o2.abs() <= eps && on_segment(a, b, d) {
        return true;
    }
    if o3.abs() <= eps && on_segment(c, d, a) {
        return true;
    }
    if o4.abs() <= eps && on_segment(c, d, b) {
        return true;
    }
    false
}

/// True when a closed polygon has no self-intersections or repeated vertices.
///
/// Adjacent edges are allowed to touch at their shared vertex.
pub fn is_simple_polygon(poly: &[Vec2]) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        for j in (i + 1)..n {
            // Skip the edge itself and its two adjacent edges.
            if j == i || j == (i + 1) % n || (j + 1) % n == i {
                continue;
            }
            let c = poly[j];
            let d = poly[(j + 1) % n];
            if segments_intersect(a, b, c, d) {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Vec<Vec2> {
        vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(100.0, 0.0),
            Vec2::new(100.0, 100.0),
            Vec2::new(0.0, 100.0),
        ]
    }

    #[test]
    fn area_and_centroid_of_square() {
        let sq = square();
        assert!((signed_area(&sq) - 10_000.0).abs() < 1e-9);
        let c = polygon_centroid(&sq);
        assert!((c - Vec2::new(50.0, 50.0)).length() < 1e-9);
        assert!(is_simple_polygon(&sq));
    }

    #[test]
    fn bowtie_is_not_simple() {
        let bowtie = vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(100.0, 100.0),
            Vec2::new(100.0, 0.0),
            Vec2::new(0.0, 100.0),
        ];
        assert!(!is_simple_polygon(&bowtie));
    }

    #[test]
    fn point_inside_and_distance() {
        let sq = square();
        assert!(point_in_polygon(Vec2::new(50.0, 50.0), &sq));
        assert!(!point_in_polygon(Vec2::new(150.0, 50.0), &sq));
        assert!((distance_point_to_polygon(Vec2::new(50.0, 10.0), &sq) - 10.0).abs() < 1e-9);
    }

    #[test]
    fn polyline_sampling() {
        let line = vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(10.0, 0.0),
            Vec2::new(10.0, 10.0),
        ];
        assert_eq!(sample_polyline(&line, 5.0), Vec2::new(5.0, 0.0));
        assert_eq!(sample_polyline(&line, 15.0), Vec2::new(10.0, 5.0));
        assert_eq!(sample_polyline(&line, 99.0), Vec2::new(10.0, 10.0));
        assert!((polyline_length(&line) - 20.0).abs() < 1e-9);
    }
}
