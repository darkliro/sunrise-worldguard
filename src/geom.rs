//! Block geometry shared by every lane.
//!
//! `BlockPos` is the same integer triple the game and the WorldEdit sibling use,
//! so no conversion layer is needed at the seam.

pub use glam::IVec2;
pub use glam::IVec3 as BlockPos;

/// An inclusive axis-aligned block box.
///
/// Inclusive is the upstream convention for regions: a cuboid from `min` to
/// `max` contains `max` itself, which is why `contains` compares against
/// `max + 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Aabb {
    /// The lowest corner, inclusive.
    pub min: BlockPos,
    /// The highest corner, inclusive.
    pub max: BlockPos,
}

impl Aabb {
    /// A box from two corners, in either order.
    pub fn new(a: BlockPos, b: BlockPos) -> Self {
        Self {
            min: a.min(b),
            max: a.max(b),
        }
    }

    /// Whether the block at `pos` is inside the box.
    pub fn contains(&self, pos: BlockPos) -> bool {
        pos.x >= self.min.x
            && pos.x <= self.max.x
            && pos.y >= self.min.y
            && pos.y <= self.max.y
            && pos.z >= self.min.z
            && pos.z <= self.max.z
    }

    /// Whether two boxes share at least one block.
    pub fn intersects(&self, other: &Aabb) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
            && self.min.z <= other.max.z
            && self.max.z >= other.min.z
    }

    /// The number of blocks in the box, saturating at `u64::MAX`.
    pub fn volume(&self) -> u64 {
        let x = (self.max.x as i64 - self.min.x as i64 + 1).max(0) as u64;
        let y = (self.max.y as i64 - self.min.y as i64 + 1).max(0) as u64;
        let z = (self.max.z as i64 - self.min.z as i64 + 1).max(0) as u64;
        x.saturating_mul(y).saturating_mul(z)
    }

    /// The `y` range, as `(min, max)`.
    pub fn y_range(&self) -> (i32, i32) {
        (self.min.y, self.max.y)
    }
}

/// The chunk containing a block.
pub fn chunk_of(pos: BlockPos) -> IVec2 {
    IVec2::new(pos.x >> 4, pos.z >> 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(x: i32, y: i32, z: i32) -> BlockPos {
        BlockPos::new(x, y, z)
    }

    #[test]
    fn normalises_corner_order() {
        let box_ = Aabb::new(pos(5, 5, 5), pos(-1, 2, 9));
        assert_eq!(box_.min, pos(-1, 2, 5));
        assert_eq!(box_.max, pos(5, 5, 9));
    }

    #[test]
    fn contains_is_inclusive_on_both_corners() {
        let box_ = Aabb::new(pos(0, 0, 0), pos(2, 2, 2));
        assert!(box_.contains(pos(0, 0, 0)));
        assert!(box_.contains(pos(2, 2, 2)));
        assert!(!box_.contains(pos(3, 2, 2)));
        assert!(!box_.contains(pos(0, -1, 0)));
    }

    #[test]
    fn intersects_counts_a_shared_block() {
        let a = Aabb::new(pos(0, 0, 0), pos(2, 2, 2));
        let b = Aabb::new(pos(2, 2, 2), pos(4, 4, 4));
        let c = Aabb::new(pos(3, 3, 3), pos(4, 4, 4));
        assert!(a.intersects(&b));
        assert!(!a.intersects(&c));
        assert!(b.intersects(&a));
    }

    #[test]
    fn volume_is_saturating() {
        assert_eq!(Aabb::new(pos(0, 0, 0), pos(1, 1, 1)).volume(), 8);
        let huge = Aabb::new(
            pos(i32::MIN, i32::MIN, i32::MIN),
            pos(i32::MAX, i32::MAX, i32::MAX),
        );
        assert_eq!(huge.volume(), u64::MAX);
    }

    #[test]
    fn chunk_of_truncates_toward_negative_infinity() {
        assert_eq!(chunk_of(pos(0, 0, 0)), IVec2::new(0, 0));
        assert_eq!(chunk_of(pos(15, 0, 15)), IVec2::new(0, 0));
        assert_eq!(chunk_of(pos(16, 0, 16)), IVec2::new(1, 1));
        assert_eq!(chunk_of(pos(-1, 0, -1)), IVec2::new(-1, -1));
        assert_eq!(chunk_of(pos(-16, 0, -16)), IVec2::new(-1, -1));
        assert_eq!(chunk_of(pos(-17, 0, -17)), IVec2::new(-2, -2));
    }
}
