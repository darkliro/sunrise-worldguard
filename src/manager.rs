//! Region manager lifecycle.
//!
//! Owner: lane **W2-C**. A manager owns one world's index, its query cache and
//! its store: add/update/remove with child strategies, dirty tracking,
//! load/save through [`RegionStore`], parent re-resolution after a load, cycle
//! rejection on `set_parent`, and limit counting for
//! `max_region_count_per_player`.
//!
//! Every mutation invalidates the query cache, which is what keeps a
//! mutate-then-query pair in the same tick correct.

use crate::domain::Member;
use crate::error::{Error, Result};
use crate::geom::BlockPos;
use crate::ids::{GLOBAL_REGION_ID, RegionId, WorldId};
use crate::index::cache::QueryCache;
use crate::index::spatial::SpatialIndex;
use crate::index::{RegionIndex, RemovalStrategy};
use crate::query::ApplicableRegionSet;
use crate::query_impl::{
    FailedLoadRegionSet, PermissiveRegionSet, QueryOption, RegionQuery, RegionResultSet,
};
use crate::region::{Region, Shape};
use crate::store::RegionStore;

/// One world's regions: the index, the cache and the store.
pub struct RegionManager<S: RegionStore> {
    world: WorldId,
    store: S,
    index: SpatialIndex,
    cache: QueryCache,
    dirty: bool,
    load_failed: bool,
    regions_enabled: bool,
}

impl<S: RegionStore> RegionManager<S> {
    /// A manager for one world, with no regions loaded.
    pub fn new(world: WorldId, store: S) -> Self {
        Self {
            world,
            store,
            index: SpatialIndex::new(),
            cache: QueryCache::new(),
            dirty: false,
            load_failed: false,
            regions_enabled: true,
        }
    }

    /// The world this manager serves.
    pub fn world(&self) -> &WorldId {
        &self.world
    }

    /// The store behind this manager.
    pub fn store(&self) -> &S {
        &self.store
    }

    /// Whether unsaved changes exist.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Whether the last load failed, which makes queries fail closed.
    pub fn load_failed(&self) -> bool {
        self.load_failed
    }

    /// Whether the region system is enabled for this world.
    pub fn regions_enabled(&self) -> bool {
        self.regions_enabled
    }

    /// Enable or disable the region system, as `regions.enable` does. Disabling
    /// it makes every query permissive.
    pub fn set_regions_enabled(&mut self, enabled: bool) {
        self.regions_enabled = enabled;
    }

    /// Replace the index with what the store holds.
    ///
    /// Parents are re-resolved in a second pass; a parent id that is not in the
    /// loaded set is cleared rather than kept as a dangling reference. A failed
    /// load leaves the previous index untouched, marks the manager failed and
    /// returns the typed error.
    pub fn load(&mut self) -> Result<()> {
        match self.store.load(&self.world) {
            Ok(regions) => {
                let regions = resolve_parents(regions);
                let mut index = SpatialIndex::new();
                for region in regions {
                    index.insert(region)?;
                }
                self.index = index;
                self.cache.invalidate_all();
                self.dirty = false;
                self.load_failed = false;
                Ok(())
            }
            Err(error) => {
                self.load_failed = true;
                Err(error)
            }
        }
    }

    /// Persist every region, replacing whatever the store held.
    pub fn save(&mut self) -> Result<()> {
        let regions: Vec<Region> = self.index.regions().into_iter().cloned().collect();
        self.store.save(&self.world, &regions)?;
        self.dirty = false;
        Ok(())
    }

    /// Persist only if something changed. Returns whether a save happened.
    pub fn save_if_dirty(&mut self) -> Result<bool> {
        if !self.dirty {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    /// Insert or replace a region, as `/rg define` and `/rg redefine` do.
    pub fn add(&mut self, region: Region) -> Result<()> {
        RegionIndex::insert(self, region)
    }

    /// A region by id.
    pub fn get(&self, id: &str) -> Option<&Region> {
        self.index.get(id)
    }

    /// Whether a region exists.
    pub fn has(&self, id: &str) -> bool {
        self.get(id).is_some()
    }

    /// Every region, highest priority first.
    pub fn regions(&self) -> Vec<&Region> {
        self.index.regions()
    }

    /// The number of regions.
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// Whether the manager holds no regions.
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// The world's global region, if it has one.
    pub fn global(&self) -> Option<&Region> {
        self.index.get(GLOBAL_REGION_ID)
    }

    /// Remove a region with the given child strategy.
    pub fn remove(&mut self, id: &str, strategy: RemovalStrategy) -> Result<Vec<Region>> {
        RegionIndex::remove(self, id, strategy)
    }

    /// Mutate a region in place, invalidating the cache and marking dirty.
    pub fn update(&mut self, id: &str, change: impl FnOnce(&mut Region)) -> Result<()> {
        let region_id = RegionId::new(id)?;
        let mut region = self
            .index
            .get(region_id.as_str())
            .cloned()
            .ok_or(Error::UnknownRegion(region_id))?;
        change(&mut region);
        RegionIndex::insert(self, region)
    }

    /// Set a region's priority.
    pub fn set_priority(&mut self, id: &str, priority: i32) -> Result<()> {
        self.update(id, |region| region.priority = priority)
    }

    /// Set or clear a region's parent, rejecting circular inheritance.
    ///
    /// Upstream `ProtectedRegion.setParent`: the region may not be its own
    /// parent, and no ancestor of the new parent may be the region itself.
    pub fn set_parent(&mut self, child: &str, parent: Option<&str>) -> Result<()> {
        let child_id = RegionId::new(child)?;
        if !self.has(child_id.as_str()) {
            return Err(Error::UnknownRegion(child_id));
        }

        let parent_id = match parent {
            Some(parent) => {
                let parent_id = RegionId::new(parent)?;
                if !self.has(parent_id.as_str()) {
                    return Err(Error::UnknownRegion(parent_id));
                }

                let mut current = Some(parent_id.clone());
                let mut steps = 0;
                while let Some(id) = current {
                    if id == child_id {
                        return Err(Error::CircularInheritance {
                            child: child_id,
                            parent: parent_id,
                        });
                    }
                    steps += 1;
                    if steps > self.len() {
                        break;
                    }
                    current = self
                        .index
                        .get(id.as_str())
                        .and_then(|region| region.parent.clone());
                }
                Some(parent_id)
            }
            None => None,
        };

        self.update(child_id.as_str(), |region| region.parent = parent_id)
    }

    /// How many regions a subject owns, for `max_region_count_per_player`.
    pub fn count_owned_by(&self, member: &Member) -> usize {
        self.index
            .regions()
            .into_iter()
            .filter(|region| region.owners.contains(member))
            .count()
    }

    /// The query surface over this manager's index and cache.
    pub fn query(&self) -> RegionQuery<'_> {
        RegionQuery::new(&self.world, &self.index).with_cache(&self.cache)
    }

    /// The set that applies at `pos`, always defined.
    ///
    /// Mirrors upstream `RegionQuery.getApplicableRegions`: disabled regions
    /// give a permissive set, a failed load gives a fail-closed set, and
    /// otherwise the real result set.
    pub fn applicable(&self, pos: BlockPos) -> Box<dyn ApplicableRegionSet> {
        if !self.regions_enabled {
            return Box::new(PermissiveRegionSet::get());
        }
        if self.load_failed {
            return Box::new(FailedLoadRegionSet::get());
        }
        Box::new(self.query().applicable(pos))
    }

    /// The set that applies to a region's area, always defined.
    pub fn applicable_to(&self, region: &Region) -> Box<dyn ApplicableRegionSet> {
        if !self.regions_enabled {
            return Box::new(PermissiveRegionSet::get());
        }
        if self.load_failed {
            return Box::new(FailedLoadRegionSet::get());
        }
        Box::new(self.query().applicable_to(region))
    }

    /// [`Self::query`] with an explicit result option, for consistency tests.
    pub fn applicable_with(&self, pos: BlockPos, option: QueryOption) -> RegionResultSet {
        self.query().applicable_with(pos, option)
    }
}

impl<S: RegionStore> RegionIndex for RegionManager<S> {
    fn get(&self, id: &str) -> Option<&Region> {
        self.index.get(id)
    }

    fn insert(&mut self, region: Region) -> Result<()> {
        self.index.insert(region)?;
        self.cache.invalidate_all();
        self.dirty = true;
        Ok(())
    }

    fn remove(&mut self, id: &str, strategy: RemovalStrategy) -> Result<Vec<Region>> {
        let removed = self.index.remove(id, strategy)?;
        self.cache.invalidate_all();
        self.dirty = true;
        Ok(removed)
    }

    fn touching(&self, pos: BlockPos, visit: &mut dyn FnMut(&Region)) {
        self.index.touching(pos, visit);
    }

    fn intersecting(&self, shape: &Shape, visit: &mut dyn FnMut(&Region)) {
        self.index.intersecting(shape, visit);
    }

    fn len(&self) -> usize {
        self.index.len()
    }

    fn regions(&self) -> Vec<&Region> {
        self.index.regions()
    }
}

/// Clear parents that do not resolve inside the loaded set.
fn resolve_parents(regions: Vec<Region>) -> Vec<Region> {
    let ids: std::collections::BTreeSet<RegionId> =
        regions.iter().map(|region| region.id.clone()).collect();
    regions
        .into_iter()
        .map(|mut region| {
            if region
                .parent
                .as_ref()
                .is_some_and(|parent| !ids.contains(parent))
            {
                region.parent = None;
            }
            region
        })
        .collect()
}
