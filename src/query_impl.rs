//! The query sets and the query surface.
//!
//! Owner: lane **W2-B**. This is upstream `RegionResultSet`,
//! `PermissiveRegionSet`, `FailedLoadRegionSet` and the `RegionQuery` facade
//! over them:
//!
//! * a real result set resolves through [`crate::resolve`];
//! * a permittive set answers everything from flag defaults (regions disabled);
//! * a failed-load set denies BUILD and explains itself through `deny-message`;
//! * wilderness is an ordinary empty result set, so defaults and membership
//!   rules still apply.
//!
//! Bypass is deliberately absent. `RegionQuery` never checks a permission;
//! [`crate::adapter::ProtectionCheck`] is the only place bypass is read.

use std::collections::BTreeMap;

use crate::error::Result;
use crate::flag::parse::get;
use crate::flag::state::{FlagValue, State, combine};
use crate::geom::BlockPos;
use crate::ids::{GLOBAL_REGION_ID, RegionId, WorldId};
use crate::index::RegionIndex;
use crate::index::cache::QueryCache;
use crate::order;
use crate::query::{ApplicableRegionSet, Membership, Subject};
use crate::region::Region;
use crate::resolve::{Resolver, as_state, build_allows, default_value};

/// Which parents a query result carries, upstream `RegionQuery.QueryOption`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryOption {
    /// The contained regions, possibly unsorted, without parents.
    None,
    /// The contained regions in normative order, without parents.
    Sort,
    /// The contained regions and every ancestor, in normative order.
    ComputeParents,
}

impl QueryOption {
    /// Whether the result list includes parent regions.
    pub fn collects_parents(self) -> bool {
        matches!(self, QueryOption::ComputeParents)
    }

    /// Whether the result list is sorted by [`crate::order`].
    pub fn sorts(self) -> bool {
        !matches!(self, QueryOption::None)
    }
}

/// A real query result: the regions that apply at one position (or to one
/// region), in normative order, plus the global region.
///
/// `ancestors` holds every reachable ancestor even when the option leaves them
/// out of [`ApplicableRegionSet::regions`], because resolution must still walk
/// the parent chain exactly as upstream's object references do.
pub struct RegionResultSet {
    regions: Vec<Region>,
    global: Option<Region>,
    ancestors: BTreeMap<RegionId, Region>,
}

impl RegionResultSet {
    /// A set from an already-ordered region list, using the list itself as the
    /// ancestor source.
    pub fn new(regions: Vec<Region>, global: Option<Region>) -> Self {
        let ancestors = regions
            .iter()
            .map(|region| (region.id.clone(), region.clone()))
            .collect();
        Self {
            regions,
            global,
            ancestors,
        }
    }

    /// A set whose ancestors are supplied separately, for options that leave
    /// them out of the visible list. The visible regions are always part of the
    /// ancestor map too, so a parent that happens to be in the list is still
    /// reachable from its children.
    pub fn with_ancestors(
        regions: Vec<Region>,
        global: Option<Region>,
        ancestors: impl IntoIterator<Item = Region>,
    ) -> Self {
        let mut map: BTreeMap<RegionId, Region> = regions
            .iter()
            .map(|region| (region.id.clone(), region.clone()))
            .collect();
        map.extend(
            ancestors
                .into_iter()
                .map(|region| (region.id.clone(), region)),
        );
        Self {
            regions,
            global,
            ancestors: map,
        }
    }

    /// The resolver for this set.
    pub fn resolver(&self) -> Resolver<'_> {
        Resolver::new(
            self.regions.iter().collect(),
            self.global.as_ref(),
            &self.ancestors,
        )
    }

    /// The global region in play, if any.
    pub fn global(&self) -> Option<&Region> {
        self.global.as_ref()
    }

    /// Query error variant of [`ApplicableRegionSet::query_all_values`].
    pub fn query_all(&self, subject: Option<&dyn Subject>, flag: &str) -> Result<Vec<FlagValue>> {
        self.resolver().query_all(subject, flag)
    }
}

impl ApplicableRegionSet for RegionResultSet {
    fn is_virtual(&self) -> bool {
        false
    }

    fn regions(&self) -> &[Region] {
        &self.regions
    }

    fn query_all_values(&self, subject: Option<&dyn Subject>, flag: &str) -> Vec<FlagValue> {
        self.query_all(subject, flag).unwrap_or_default()
    }

    fn query_value(&self, subject: Option<&dyn Subject>, flag: &str) -> Option<FlagValue> {
        self.resolver().query_value(subject, flag).ok().flatten()
    }

    fn query_state(&self, subject: Option<&dyn Subject>, flag: &str) -> Option<State> {
        self.resolver().query_state(subject, &[flag]).ok().flatten()
    }

    fn query_map_value(
        &self,
        subject: Option<&dyn Subject>,
        flag: &str,
        key: &str,
        fallback: Option<&str>,
    ) -> Option<FlagValue> {
        self.resolver()
            .query_map_value(subject, flag, key, fallback)
            .ok()
            .flatten()
    }

    fn membership(&self, subject: &dyn Subject) -> Membership {
        self.resolver().membership(subject)
    }
}

/// The set returned when the region system is disabled.
///
/// Upstream `PermissiveRegionSet` permits everything: flags answer their
/// defaults, and BUILD is an explicit `DENY` so a caller cannot mistake the
/// virtual set for permission to build.
#[derive(Clone, Copy, Debug, Default)]
pub struct PermissiveRegionSet;

impl PermissiveRegionSet {
    /// The singleton, mirroring upstream's private constructor.
    pub fn get() -> Self {
        Self
    }
}

impl ApplicableRegionSet for PermissiveRegionSet {
    fn is_virtual(&self) -> bool {
        true
    }

    fn regions(&self) -> &[Region] {
        &[]
    }

    fn query_all_values(&self, _subject: Option<&dyn Subject>, flag: &str) -> Vec<FlagValue> {
        if flag == "build" {
            return vec![FlagValue::State(State::Deny)];
        }
        get(flag).and_then(default_value).into_iter().collect()
    }

    fn query_value(&self, _subject: Option<&dyn Subject>, flag: &str) -> Option<FlagValue> {
        if flag == "build" {
            return Some(FlagValue::State(State::Deny));
        }
        get(flag).and_then(default_value)
    }

    fn query_state(&self, subject: Option<&dyn Subject>, flag: &str) -> Option<State> {
        self.query_value(subject, flag)
            .and_then(|value| as_state(&value))
    }

    fn query_map_value(
        &self,
        _subject: Option<&dyn Subject>,
        _flag: &str,
        _key: &str,
        fallback: Option<&str>,
    ) -> Option<FlagValue> {
        fallback.and_then(get).and_then(default_value)
    }

    fn membership(&self, _subject: &dyn Subject) -> Membership {
        Membership::Success
    }
}

/// The message upstream reports when a world's region data failed to load.
pub const FAILED_LOAD_MESSAGE: &str = "Region data for WorldGuard failed to load for this world, so \
     everything has been protected as a precaution. Please inform a server administrator.";

/// The set returned when a world's region data failed to load.
///
/// Upstream `FailedLoadRegionSet` fails closed: BUILD is `DENY`, `deny-message`
/// explains the failure, and every other flag answers its default.
#[derive(Clone, Copy, Debug, Default)]
pub struct FailedLoadRegionSet;

impl FailedLoadRegionSet {
    /// The singleton, mirroring upstream's private constructor.
    pub fn get() -> Self {
        Self
    }
}

impl ApplicableRegionSet for FailedLoadRegionSet {
    fn is_virtual(&self) -> bool {
        true
    }

    fn regions(&self) -> &[Region] {
        &[]
    }

    fn query_all_values(&self, _subject: Option<&dyn Subject>, flag: &str) -> Vec<FlagValue> {
        if flag == "build" {
            return vec![FlagValue::State(State::Deny)];
        }
        if flag == "deny-message" {
            return vec![FlagValue::Text(FAILED_LOAD_MESSAGE.to_owned())];
        }
        get(flag).and_then(default_value).into_iter().collect()
    }

    fn query_value(&self, _subject: Option<&dyn Subject>, flag: &str) -> Option<FlagValue> {
        if flag == "build" {
            return Some(FlagValue::State(State::Deny));
        }
        if flag == "deny-message" {
            return Some(FlagValue::Text(FAILED_LOAD_MESSAGE.to_owned()));
        }
        get(flag).and_then(default_value)
    }

    fn query_state(&self, subject: Option<&dyn Subject>, flag: &str) -> Option<State> {
        self.query_value(subject, flag)
            .and_then(|value| as_state(&value))
    }

    fn query_map_value(
        &self,
        _subject: Option<&dyn Subject>,
        _flag: &str,
        _key: &str,
        fallback: Option<&str>,
    ) -> Option<FlagValue> {
        fallback.and_then(get).and_then(default_value)
    }

    fn membership(&self, _subject: &dyn Subject) -> Membership {
        Membership::Fail
    }
}

/// A world's query surface: everything a listener calls.
///
/// The query never checks bypass and never trusts a client. It always returns a
/// set, real or virtual.
pub struct RegionQuery<'a> {
    world: &'a WorldId,
    index: &'a dyn RegionIndex,
    cache: Option<&'a QueryCache>,
}

impl<'a> RegionQuery<'a> {
    /// A query over an index, without a cache.
    pub fn new(world: &'a WorldId, index: &'a dyn RegionIndex) -> Self {
        Self {
            world,
            index,
            cache: None,
        }
    }

    /// Attach the cache the owning manager invalidates on mutation.
    pub fn with_cache(mut self, cache: &'a QueryCache) -> Self {
        self.cache = Some(cache);
        self
    }

    /// The regions applying at `pos`, with parents and sorting.
    pub fn applicable(&self, pos: BlockPos) -> RegionResultSet {
        self.applicable_with(pos, QueryOption::ComputeParents)
    }

    /// The regions applying at `pos`, under an explicit option.
    pub fn applicable_with(&self, pos: BlockPos, option: QueryOption) -> RegionResultSet {
        let cached = match self.cache {
            Some(cache) => cache.contains(self.index, self.world, pos),
            None => self.compute(pos),
        };

        self.result_set(
            &cached.touching,
            &cached.with_parents,
            cached.global,
            option,
        )
    }

    /// The regions intersecting `region`, with parents and sorting.
    pub fn applicable_to(&self, region: &Region) -> RegionResultSet {
        self.applicable_to_with(region, QueryOption::ComputeParents)
    }

    /// The regions intersecting `region`, under an explicit option.
    pub fn applicable_to_with(&self, region: &Region, option: QueryOption) -> RegionResultSet {
        let mut touching: Vec<RegionId> = Vec::new();
        self.index
            .intersecting(&region.shape, &mut |found| touching.push(found.id.clone()));

        let mut with_parents = touching.clone();
        let mut seen = touching.clone();
        for id in &touching {
            let mut parent = self.index.get(id.as_str()).and_then(|r| r.parent.clone());
            while let Some(parent_id) = parent {
                if seen.contains(&parent_id) {
                    break;
                }
                let Some(parent_region) = self.index.get(parent_id.as_str()) else {
                    break;
                };
                seen.push(parent_id.clone());
                with_parents.push(parent_id.clone());
                parent = parent_region.parent.clone();
            }
        }

        let global = self
            .index
            .get(GLOBAL_REGION_ID)
            .map(|region| region.id.clone());
        self.result_set(&touching, &with_parents, global, option)
    }

    /// The effective value of one flag at `pos`.
    pub fn query_value(
        &self,
        pos: BlockPos,
        subject: Option<&dyn Subject>,
        flag: &str,
    ) -> Option<FlagValue> {
        self.applicable(pos).query_value(subject, flag)
    }

    /// The folded state of one flag at `pos`.
    pub fn query_state(
        &self,
        pos: BlockPos,
        subject: Option<&dyn Subject>,
        flag: &str,
    ) -> Option<State> {
        self.applicable(pos).query_state(subject, flag)
    }

    /// Every effective value of one flag at `pos`.
    pub fn query_all_values(
        &self,
        pos: BlockPos,
        subject: Option<&dyn Subject>,
        flag: &str,
    ) -> Vec<FlagValue> {
        self.applicable(pos).query_all_values(subject, flag)
    }

    /// A keyed map-flag value at `pos`, with an optional fallback flag.
    pub fn query_map_value(
        &self,
        pos: BlockPos,
        subject: Option<&dyn Subject>,
        flag: &str,
        key: &str,
        fallback: Option<&str>,
    ) -> Option<FlagValue> {
        self.applicable(pos)
            .query_map_value(subject, flag, key, fallback)
    }

    /// Whether the given state flags fold to `ALLOW` at `pos`.
    pub fn test_state(&self, pos: BlockPos, subject: Option<&dyn Subject>, flags: &[&str]) -> bool {
        let set = self.applicable(pos);
        query_state_flags(&set, subject, flags) == Some(State::Allow)
    }

    /// Whether BUILD, overridable by `extra`, permits the action at `pos`.
    pub fn test_build(&self, pos: BlockPos, subject: Option<&dyn Subject>, extra: &[&str]) -> bool {
        let set = self.applicable(pos);
        if extra.is_empty() {
            return set.query_state(subject, "build") == Some(State::Allow);
        }
        build_allows(
            set.query_state(subject, "build"),
            query_state_flags(&set, subject, extra),
        )
    }

    /// [`Self::test_build`] with a map flag layered in before the extra flags.
    pub fn test_build_map(
        &self,
        pos: BlockPos,
        subject: Option<&dyn Subject>,
        flag: &str,
        key: &str,
        fallback: Option<&str>,
        extra: &[&str],
    ) -> bool {
        let set = self.applicable(pos);
        let map = set
            .query_map_value(subject, flag, key, fallback)
            .and_then(|value| as_state(&value));
        build_allows(
            set.query_state(subject, "build"),
            combine(&[map, query_state_flags(&set, subject, extra)]),
        )
    }

    fn compute(&self, pos: BlockPos) -> crate::index::cache::CachedRegions {
        crate::index::cache::CachedRegions::compute(self.index, pos)
    }

    /// Materialise the set for one option out of the two cached id lists.
    fn result_set(
        &self,
        touching: &[RegionId],
        with_parents: &[RegionId],
        global_id: Option<RegionId>,
        option: QueryOption,
    ) -> RegionResultSet {
        let ids = if option.collects_parents() {
            with_parents
        } else {
            touching
        };

        let mut regions: Vec<Region> = ids
            .iter()
            .filter_map(|id| self.index.get(id.as_str()))
            .cloned()
            .collect();
        if option.sorts() {
            order::sort(&mut regions);
        }

        let global = global_id
            .as_ref()
            .and_then(|id| self.index.get(id.as_str()))
            .cloned();
        let ancestors = self.ancestors(&regions);
        RegionResultSet::with_ancestors(regions, global, ancestors)
    }

    fn ancestors(&self, regions: &[Region]) -> Vec<Region> {
        let mut ancestors: Vec<Region> = Vec::new();
        let mut seen: Vec<RegionId> = regions.iter().map(|region| region.id.clone()).collect();
        for region in regions {
            let mut parent = region.parent.clone();
            while let Some(parent_id) = parent {
                if seen.contains(&parent_id) {
                    break;
                }
                let Some(parent_region) = self.index.get(parent_id.as_str()) else {
                    break;
                };
                seen.push(parent_id.clone());
                ancestors.push(parent_region.clone());
                parent = parent_region.parent.clone();
            }
        }
        ancestors
    }
}

/// Fold several state flags into one state, stopping at the first `DENY`.
pub fn query_state_flags(
    set: &dyn ApplicableRegionSet,
    subject: Option<&dyn Subject>,
    flags: &[&str],
) -> Option<State> {
    let mut value = None;
    for flag in flags {
        let next = set.query_state(subject, flag);
        value = combine(&[value, next]);
        if value == Some(State::Deny) {
            break;
        }
    }
    value
}
