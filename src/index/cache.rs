//! The query cache.
//!
//! Owner: lane **W2-B**. Upstream memoises the `ApplicableRegionSet` per
//! `(world, block position)` and clears the whole map on any region change. The
//! observable part is staleness and the shared containment walk between
//! options, so this caches the *contained region ids* for a position and both
//! variants (without and with parents) and leaves materialising the set to
//! [`crate::query_impl`].
//!
//! Invalidation is explicit: [`QueryCache::invalidate_all`] is called by the
//! manager on every mutation that can change containment. The cache is reachable
//! from any thread that shares the plugin, so a `RwLock` guards the map.

use std::collections::HashMap;
use std::sync::{PoisonError, RwLock};

use crate::geom::BlockPos;
use crate::ids::{GLOBAL_REGION_ID, RegionId, WorldId};
use crate::index::RegionIndex;

/// A cache key: one world and one block position.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct CacheKey {
    world: WorldId,
    x: i32,
    y: i32,
    z: i32,
}

/// The contained regions for one position.
#[derive(Clone, Debug, Default)]
pub struct CachedRegions {
    /// Regions containing the position, in index order, without parents.
    pub touching: Vec<RegionId>,
    /// The same set plus every ancestor, in index order.
    pub with_parents: Vec<RegionId>,
    /// The world's global region, if it has one.
    pub global: Option<RegionId>,
}

impl CachedRegions {
    /// Compute the contained regions and their ancestors at `pos`.
    pub fn compute(index: &dyn RegionIndex, pos: BlockPos) -> Self {
        let mut touching: Vec<RegionId> = Vec::new();
        index.touching(pos, &mut |region| touching.push(region.id.clone()));

        let mut with_parents = touching.clone();
        let mut seen: Vec<RegionId> = touching.clone();
        for id in &touching {
            let Some(region) = index.get(id.as_str()) else {
                continue;
            };
            let mut parent = region.parent.clone();
            while let Some(parent_id) = parent {
                if seen.contains(&parent_id) {
                    break;
                }
                if let Some(parent_region) = index.get(parent_id.as_str()) {
                    seen.push(parent_id.clone());
                    with_parents.push(parent_id.clone());
                    parent = parent_region.parent.clone();
                } else {
                    break;
                }
            }
        }

        let global = index.get(GLOBAL_REGION_ID).map(|region| region.id.clone());

        Self {
            touching,
            with_parents,
            global,
        }
    }
}

/// A wholesale-invalidated memo of contained regions.
#[derive(Debug, Default)]
pub struct QueryCache {
    entries: RwLock<HashMap<CacheKey, CachedRegions>>,
}

impl QueryCache {
    /// An empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// The contained regions at `pos`, computing and memoising them on a miss.
    ///
    /// Both variants are filled on one miss: the parent set is derived from the
    /// same containment walk, which is upstream's cache-sharing shortcut.
    pub fn contains(
        &self,
        index: &dyn RegionIndex,
        world: &WorldId,
        pos: BlockPos,
    ) -> CachedRegions {
        let key = CacheKey {
            world: world.clone(),
            x: pos.x,
            y: pos.y,
            z: pos.z,
        };

        if let Some(hit) = self
            .entries
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
        {
            return hit.clone();
        }

        let cached = CachedRegions::compute(index, pos);
        self.entries
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, cached.clone());
        cached
    }

    /// Drop every entry. Called on any region mutation.
    pub fn invalidate_all(&self) {
        self.entries
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// The number of memoised positions, for tests and diagnostics.
    pub fn len(&self) -> usize {
        self.entries
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// Whether the cache holds nothing.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
