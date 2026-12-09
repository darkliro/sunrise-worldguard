//! Region containment.
//!
//! Owner: lane **W1-B**. This is a port of upstream's `contains` methods, not a
//! rewrite: the polygon walk's edge asymmetry is what makes adjacent polygons
//! agree with the game's block coverage.

use crate::geom::BlockPos;
use crate::region::{Region, Shape};

impl Shape {
    /// Whether the block at `pos` is inside this shape.
    ///
    /// Cuboids are inclusive on both corners (`min <= p <= max`); the global
    /// shape contains nothing and is handled by resolution separately.
    pub fn contains(&self, pos: BlockPos) -> bool {
        match self {
            Shape::Cuboid { min, max } => {
                let x = pos.x as i64;
                let y = pos.y as i64;
                let z = pos.z as i64;
                x >= min.x as i64
                    && x < max.x as i64 + 1
                    && y >= min.y as i64
                    && y < max.y as i64 + 1
                    && z >= min.z as i64
                    && z < max.z as i64 + 1
            }
            Shape::Poly2d {
                points,
                min_y,
                max_y,
            } => {
                if pos.y < *min_y || pos.y > *max_y {
                    return false;
                }
                match self.bounds() {
                    Some(bounds)
                        if pos.x >= bounds.min.x
                            && pos.x <= bounds.max.x
                            && pos.z >= bounds.min.z
                            && pos.z <= bounds.max.z => {}
                    _ => return false,
                }
                polygon_contains(points, pos.x, pos.z)
            }
            Shape::Global => false,
        }
    }
}

impl Region {
    /// Whether the block at `pos` is inside this region.
    pub fn contains(&self, pos: BlockPos) -> bool {
        self.shape.contains(pos)
    }
}

/// The upstream scanline walk over the XZ polygon, with the exact `x`-oriented
/// half-open edge rule.
fn polygon_contains(points: &[crate::geom::IVec2], target_x: i32, target_z: i32) -> bool {
    let npoints = points.len();
    if npoints == 0 {
        return false;
    }

    let mut inside = false;
    let mut x_old = points[npoints - 1].x;
    let mut z_old = points[npoints - 1].y;

    for point in points {
        let x_new = point.x;
        let z_new = point.y;

        if x_new == target_x && z_new == target_z {
            return true;
        }

        let (x1, x2, z1, z2) = if x_new > x_old {
            (x_old, x_new, z_old, z_new)
        } else {
            (x_new, x_old, z_new, z_old)
        };

        if x1 <= target_x && target_x <= x2 {
            let crossproduct = (target_z as i128 - z1 as i128) * (x2 as i128 - x1 as i128)
                - (z2 as i128 - z1 as i128) * (target_x as i128 - x1 as i128);
            if crossproduct == 0 {
                if (z1 <= target_z) == (target_z <= z2) {
                    return true;
                }
            } else if crossproduct < 0 && x1 != target_x {
                inside = !inside;
            }
        }

        x_old = x_new;
        z_old = z_new;
    }

    inside
}
