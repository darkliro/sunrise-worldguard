//! Region overlap.
//!
//! Owner: lane **W1-B**. Upstream rejects on the 3D bounding box, then
//! intersects the XZ polygons with `java.awt.geom.Area` (even-odd). Cuboids are
//! rectangles in that space, and a cuboid/cuboid pair is decided by the
//! bounding box alone. Non-physical regions are excluded from every result.
//!
//! The predicate is exact integer arithmetic: it reports a true intersection
//! only when the two outlines share positive area, so edge and vertex contact
//! is not an overlap.

use crate::geom::IVec2;
use crate::region::{Region, Shape};

impl Shape {
    /// Whether this shape and `other` share physical area.
    pub fn intersects(&self, other: &Shape) -> bool {
        intersects_shapes(self, other)
    }
}

impl Region {
    /// Whether this region and `other` share physical area.
    pub fn intersects(&self, other: &Region) -> bool {
        intersects_shapes(&self.shape, &other.shape)
    }

    /// Every physical region in `regions` that intersects this one, in source
    /// order. A global region intersects nothing, including itself.
    pub fn intersecting_regions<'a>(
        &self,
        regions: impl IntoIterator<Item = &'a Region>,
    ) -> Vec<&'a Region> {
        if !self.is_physical() {
            return Vec::new();
        }
        regions
            .into_iter()
            .filter(|region| region.is_physical() && self.intersects(region))
            .collect()
    }
}

fn intersects_shapes(a: &Shape, b: &Shape) -> bool {
    let (Some(bounds_a), Some(bounds_b)) = (a.bounds(), b.bounds()) else {
        return false;
    };
    if !bounds_a.intersects(&bounds_b) {
        return false;
    }
    match (a, b) {
        (Shape::Cuboid { .. }, Shape::Cuboid { .. }) => true,
        _ => polygons_overlap(&outline(a), &outline(b)),
    }
}

#[derive(Clone, Copy)]
struct Point {
    x: i64,
    z: i64,
}

impl From<IVec2> for Point {
    fn from(value: IVec2) -> Self {
        Self {
            x: value.x as i64,
            z: value.y as i64,
        }
    }
}

/// The XZ outline. A cuboid covers blocks `min..=max`, so as a continuous
/// rectangle it spans `[min, max + 1)`, matching upstream's `Rectangle`.
fn outline(shape: &Shape) -> Vec<Point> {
    match shape {
        Shape::Cuboid { min, max } => vec![
            Point {
                x: min.x as i64,
                z: min.z as i64,
            },
            Point {
                x: max.x as i64 + 1,
                z: min.z as i64,
            },
            Point {
                x: max.x as i64 + 1,
                z: max.z as i64 + 1,
            },
            Point {
                x: min.x as i64,
                z: max.z as i64 + 1,
            },
        ],
        Shape::Poly2d { points, .. } => points.iter().copied().map(Point::from).collect(),
        Shape::Global => Vec::new(),
    }
}

fn cross(origin: Point, a: Point, b: Point) -> i128 {
    (a.x - origin.x) as i128 * (b.z - origin.z) as i128
        - (a.z - origin.z) as i128 * (b.x - origin.x) as i128
}

fn on_segment(point: Point, a: Point, b: Point) -> bool {
    cross(a, b, point) == 0
        && point.x >= a.x.min(b.x)
        && point.x <= a.x.max(b.x)
        && point.z >= a.z.min(b.z)
        && point.z <= a.z.max(b.z)
}

fn segments_properly_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let o1 = cross(a, b, c);
    let o2 = cross(a, b, d);
    let o3 = cross(c, d, a);
    let o4 = cross(c, d, b);
    ((o1 > 0 && o2 < 0) || (o1 < 0 && o2 > 0)) && ((o3 > 0 && o4 < 0) || (o3 < 0 && o4 > 0))
}

fn point_strictly_inside(point: Point, polygon: &[Point]) -> bool {
    let n = polygon.len();
    if n < 3 {
        return false;
    }
    for i in 0..n {
        if on_segment(point, polygon[i], polygon[(i + 1) % n]) {
            return false;
        }
    }

    let mut inside = false;
    let mut previous = polygon[n - 1];
    for &current in polygon {
        if (current.z > point.z) != (previous.z > point.z) {
            let dz = (current.z - previous.z) as i128;
            let lhs = (point.x - previous.x) as i128 * dz;
            let rhs = (current.x - previous.x) as i128 * (point.z - previous.z) as i128;
            let left_of_edge = if dz > 0 { lhs < rhs } else { lhs > rhs };
            if left_of_edge {
                inside = !inside;
            }
        }
        previous = current;
    }
    inside
}

fn polygons_overlap(a: &[Point], b: &[Point]) -> bool {
    if a.len() < 3 || b.len() < 3 {
        return false;
    }

    for i in 0..a.len() {
        let a1 = a[i];
        let a2 = a[(i + 1) % a.len()];
        for j in 0..b.len() {
            if segments_properly_cross(a1, a2, b[j], b[(j + 1) % b.len()]) {
                return true;
            }
        }
    }

    if a.iter().any(|&point| point_strictly_inside(point, b)) {
        return true;
    }
    if b.iter().any(|&point| point_strictly_inside(point, a)) {
        return true;
    }

    shares_edge_interior(a, b)
}

/// Two polygons that share part of an edge with their interiors on the same
/// side overlap with positive area even though no vertex is strictly inside and
/// no edge crosses.
fn shares_edge_interior(a: &[Point], b: &[Point]) -> bool {
    let Some(orientation_a) = orientation(a) else {
        return false;
    };
    let Some(orientation_b) = orientation(b) else {
        return false;
    };

    for i in 0..a.len() {
        let a1 = a[i];
        let a2 = a[(i + 1) % a.len()];
        let dx_a = a2.x - a1.x;
        let dz_a = a2.z - a1.z;
        let length_a = dx_a as i128 * dx_a as i128 + dz_a as i128 * dz_a as i128;
        if length_a == 0 {
            continue;
        }

        for j in 0..b.len() {
            let b1 = b[j];
            let b2 = b[(j + 1) % b.len()];
            if cross(a1, a2, b1) != 0 || cross(a1, a2, b2) != 0 {
                continue;
            }

            let t1 = (b1.x - a1.x) as i128 * dx_a as i128 + (b1.z - a1.z) as i128 * dz_a as i128;
            let t2 = (b2.x - a1.x) as i128 * dx_a as i128 + (b2.z - a1.z) as i128 * dz_a as i128;
            let low = t1.min(t2).max(0);
            let high = t1.max(t2).min(length_a);
            if low >= high {
                continue;
            }

            let dx_b = b2.x - b1.x;
            let dz_b = b2.z - b1.z;
            let normal_a = (
                orientation_a as i128 * -(dz_a as i128),
                orientation_a as i128 * dx_a as i128,
            );
            let normal_b = (
                orientation_b as i128 * -(dz_b as i128),
                orientation_b as i128 * dx_b as i128,
            );
            if normal_a.0 * normal_b.0 + normal_a.1 * normal_b.1 > 0 {
                return true;
            }
        }
    }
    false
}

/// `Some(1)` for counter-clockwise, `Some(-1)` for clockwise, `None` when the
/// signed area is zero (a degenerate or self-cancelling outline).
fn orientation(polygon: &[Point]) -> Option<i32> {
    let mut area = 0i128;
    for i in 0..polygon.len() {
        let a = polygon[i];
        let b = polygon[(i + 1) % polygon.len()];
        area += a.x as i128 * b.z as i128 - b.x as i128 * a.z as i128;
    }
    match area.cmp(&0) {
        std::cmp::Ordering::Greater => Some(1),
        std::cmp::Ordering::Less => Some(-1),
        std::cmp::Ordering::Equal => None,
    }
}
