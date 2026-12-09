//! Region indexes.
//!
//! Owner: **ARCH** for this trait; lane **W1-D** owns `spatial.rs` and lane
//! **W2-B** owns `cache.rs`.
//!
//! The trait is deliberately independent of the data structure behind it. What
//! is *not* free is the result: `touching` and `intersecting` must visit exactly
//! the regions upstream's `applyContaining` / `applyIntersecting` visit, because
//! resolution depends on the set, not on the traversal.

pub mod cache;
pub mod spatial;

use crate::error::Result;
use crate::geom::BlockPos;
use crate::region::{Region, Shape};

/// What happens to a removed region's children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemovalStrategy {
    /// Delete the whole subtree, as `/rg remove` does by default.
    RemoveChildren,
    /// Keep the children but clear their parent, as `/rg remove -u` does.
    UnremoveChildren,
}

/// A set of regions that can be looked up by id and by position.
pub trait RegionIndex {
    /// A region by id.
    fn get(&self, id: &str) -> Option<&Region>;

    /// Insert or replace a region.
    fn insert(&mut self, region: Region) -> Result<()>;

    /// Remove a region, returning everything that was removed.
    fn remove(&mut self, id: &str, strategy: RemovalStrategy) -> Result<Vec<Region>>;

    /// Visit every region containing `pos`.
    fn touching(&self, pos: BlockPos, visit: &mut dyn FnMut(&Region));

    /// Visit every physical region intersecting `shape`.
    fn intersecting(&self, shape: &Shape, visit: &mut dyn FnMut(&Region));

    /// The number of regions.
    fn len(&self) -> usize;

    /// Every region, for `/rg list` and for saving.
    fn regions(&self) -> Vec<&Region>;

    /// Whether the index is empty.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
