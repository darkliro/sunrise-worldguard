//! Region geometry, as data.
//!
//! Owner: **W1-B**. Containment and overlap are deliberately *not* here: they
//! live in `contains.rs` and `overlap.rs` so this file stays a pure data
//! contract that the store, the index and the resolver can all rely on.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::geom::{Aabb, BlockPos, IVec2};
use crate::region::{self, RegionType};

/// The shape of a region.
///
/// All coordinates are block coordinates and all bounds are inclusive, matching
/// upstream: a cuboid from `min` to `max` contains `max`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    /// An axis-aligned box.
    Cuboid {
        /// The lowest corner, inclusive.
        min: BlockPos,
        /// The highest corner, inclusive.
        max: BlockPos,
    },
    /// An XZ polygon between two Y levels.
    ///
    /// `points` are in XZ order; the polygon closes implicitly from the last
    /// point to the first. `min_y` and `max_y` are inclusive.
    Poly2d {
        /// The polygon vertices, in order.
        points: Vec<IVec2>,
        /// The lowest Y level, inclusive.
        min_y: i32,
        /// The highest Y level, inclusive.
        max_y: i32,
    },
    /// The region with id `__global__`: no area at all, only flags.
    Global,
}

impl Shape {
    /// A box from two corners, in either order.
    pub fn cuboid(a: BlockPos, b: BlockPos) -> Self {
        Shape::Cuboid {
            min: a.min(b),
            max: a.max(b),
        }
    }

    /// A polygon, validated.
    pub fn polygon(points: Vec<IVec2>, min_y: i32, max_y: i32) -> Result<Self> {
        region::validate_polygon(&points, min_y, max_y)?;
        Ok(Shape::Poly2d {
            points,
            min_y,
            max_y,
        })
    }

    /// The global shape.
    pub fn global() -> Self {
        Shape::Global
    }

    /// The region type this shape is stored as.
    pub fn kind(&self) -> RegionType {
        match self {
            Shape::Cuboid { .. } => RegionType::Cuboid,
            Shape::Poly2d { .. } => RegionType::Poly2d,
            Shape::Global => RegionType::Global,
        }
    }

    /// The bounding box, or `None` for the global shape.
    pub fn bounds(&self) -> Option<Aabb> {
        match self {
            Shape::Cuboid { min, max } => Some(Aabb {
                min: *min,
                max: *max,
            }),
            Shape::Poly2d {
                points,
                min_y,
                max_y,
            } => {
                let mut min = BlockPos::new(i32::MAX, *min_y, i32::MAX);
                let mut max = BlockPos::new(i32::MIN, *max_y, i32::MIN);
                for point in points {
                    min.x = min.x.min(point.x);
                    min.z = min.z.min(point.y);
                    max.x = max.x.max(point.x);
                    max.z = max.z.max(point.y);
                }
                Some(Aabb { min, max })
            }
            Shape::Global => None,
        }
    }

    /// The polygon vertices, empty for other shapes.
    pub fn points(&self) -> &[IVec2] {
        match self {
            Shape::Poly2d { points, .. } => points,
            _ => &[],
        }
    }

    /// The inclusive Y range, or `None` for the global shape.
    pub fn y_range(&self) -> Option<(i32, i32)> {
        match self {
            Shape::Cuboid { min, max } => Some((min.y, max.y)),
            Shape::Poly2d { min_y, max_y, .. } => Some((*min_y, *max_y)),
            Shape::Global => None,
        }
    }

    /// The number of blocks.
    ///
    /// Two upstream quirks are preserved on purpose:
    ///
    /// * cuboid volume is clamped to `i32::MAX`, because `/rg claim` compares it
    ///   against a configured `int` limit;
    /// * polygon volume is **0**. Upstream's `volume()` for polygons is a
    ///   documented `TODO` that returns zero, and `/rg claim` refuses polygons
    ///   outright, so nothing ever depends on a real value.
    pub fn volume(&self) -> u64 {
        match self {
            Shape::Cuboid { .. } => {
                let block_count = self.bounds().map_or(0, |bounds| bounds.volume());
                block_count.min(i32::MAX as u64)
            }
            Shape::Poly2d { .. } | Shape::Global => 0,
        }
    }

    /// Shorthand for the cuboid corners, if this is a cuboid.
    pub fn as_cuboid(&self) -> Option<(BlockPos, BlockPos)> {
        match self {
            Shape::Cuboid { min, max } => Some((*min, *max)),
            _ => None,
        }
    }
}

impl TryFrom<Shape> for Aabb {
    type Error = Error;

    fn try_from(shape: Shape) -> Result<Self> {
        shape
            .bounds()
            .ok_or_else(|| Error::Usage("a global region has no bounding box".to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i32, y: i32, z: i32) -> BlockPos {
        BlockPos::new(x, y, z)
    }

    #[test]
    fn cuboid_bounds_and_volume() {
        let shape = Shape::cuboid(p(2, 3, 4), p(0, 0, 0));
        assert_eq!(
            shape.bounds(),
            Some(Aabb {
                min: p(0, 0, 0),
                max: p(2, 3, 4)
            })
        );
        assert_eq!(shape.volume(), 3 * 4 * 5);
        assert_eq!(shape.y_range(), Some((0, 3)));
        assert_eq!(shape.as_cuboid(), Some((p(0, 0, 0), p(2, 3, 4))));
    }

    #[test]
    fn cuboid_volume_saturates_at_i32_max() {
        let shape = Shape::cuboid(p(i32::MIN, i32::MIN, i32::MIN), p(i32::MAX, 0, i32::MAX));
        assert_eq!(shape.volume(), i32::MAX as u64);
    }

    #[test]
    fn poly2d_bounds_span_points_and_y_range() {
        let points = vec![
            IVec2::new(0, 0),
            IVec2::new(5, 0),
            IVec2::new(5, 4),
            IVec2::new(-2, 4),
        ];
        let shape = Shape::polygon(points.clone(), 10, 20).unwrap();
        assert_eq!(
            shape.bounds(),
            Some(Aabb {
                min: p(-2, 10, 0),
                max: p(5, 20, 4)
            })
        );
        assert_eq!(shape.points(), points.as_slice());
        assert_eq!(shape.volume(), 0, "upstream returns 0 for polygons");
        assert_eq!(shape.y_range(), Some((10, 20)));
    }

    #[test]
    fn global_has_no_bounds() {
        let shape = Shape::global();
        assert_eq!(shape.bounds(), None);
        assert_eq!(shape.volume(), 0);
        assert_eq!(shape.y_range(), None);
        assert!(shape.as_cuboid().is_none());
    }

    #[test]
    fn kinds_match_the_storage_names() {
        assert_eq!(Shape::global().kind().as_str(), "global");
        assert_eq!(
            Shape::cuboid(p(0, 0, 0), p(1, 1, 1)).kind().as_str(),
            "cuboid"
        );
        assert_eq!(
            Shape::polygon(vec![IVec2::ZERO, IVec2::new(1, 0), IVec2::new(0, 1)], 0, 1)
                .unwrap()
                .kind()
                .as_str(),
            "poly2d"
        );
    }
}
