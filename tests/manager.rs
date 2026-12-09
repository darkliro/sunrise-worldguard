//! Region manager lifecycle.
//!
//! Owner: lane **W2-C**. Covers add/update/remove with child strategies, dirty
//! tracking, load/save through the store, parent re-resolution after a load,
//! `set_parent` cycle rejection, owned-region counting, and the manager's query
//! surface (including the two virtual sets and cache invalidation on mutation).

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use sunrise_worldguard::domain::Member;
use sunrise_worldguard::error::{Error, Result};
use sunrise_worldguard::flag::state::{FlagValue, State};
use sunrise_worldguard::geom::{BlockPos, IVec2};
use sunrise_worldguard::ids::{RegionId, WorldId};
use sunrise_worldguard::index::RemovalStrategy;
use sunrise_worldguard::manager::RegionManager;
use sunrise_worldguard::query_impl::FAILED_LOAD_MESSAGE;
use sunrise_worldguard::region::{Region, Shape};
use sunrise_worldguard::resolve::PlayerSubject;
use sunrise_worldguard::store::RegionStore;

const BUILD: &str = "build";
const MOB_SPAWNING: &str = "mob-spawning";
const FIRE_SPREAD: &str = "fire-spread";

#[derive(Default)]
struct MemoryStore {
    data: RefCell<BTreeMap<WorldId, Vec<Region>>>,
    fail_load: Cell<bool>,
    fail_save: Cell<bool>,
    saves: Cell<usize>,
}

impl MemoryStore {
    fn with_regions(world: &WorldId, regions: Vec<Region>) -> Self {
        let store = Self::default();
        store.data.borrow_mut().insert(world.clone(), regions);
        store
    }

    fn region(&self, world: &WorldId, id: &str) -> Option<Region> {
        self.data
            .borrow()
            .get(world)?
            .iter()
            .find(|region| region.id.as_str() == id)
            .cloned()
    }
}

impl RegionStore for MemoryStore {
    fn name(&self) -> &str {
        "memory:regions"
    }

    fn load(&self, world: &WorldId) -> Result<Vec<Region>> {
        if self.fail_load.get() {
            return Err(Error::Storage("load failed".to_owned()));
        }
        Ok(self.data.borrow().get(world).cloned().unwrap_or_default())
    }

    fn save(&self, world: &WorldId, regions: &[Region]) -> Result<()> {
        if self.fail_save.get() {
            return Err(Error::Storage("save failed".to_owned()));
        }
        self.data
            .borrow_mut()
            .insert(world.clone(), regions.to_vec());
        self.saves.set(self.saves.get() + 1);
        Ok(())
    }
}

fn pos(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn world() -> WorldId {
    WorldId::new("minecraft:overworld")
}

fn cuboid(id: &str, priority: i32, min: BlockPos, max: BlockPos) -> Region {
    let mut region = Region::new(RegionId::new(id).unwrap(), Shape::cuboid(min, max));
    region.priority = priority;
    region
}

fn unit(id: &str, priority: i32) -> Region {
    cuboid(id, priority, pos(0, 0, 0), pos(1, 1, 1))
}

fn set_state(region: &mut Region, flag: &str, state: State) {
    region
        .flags
        .insert(flag.to_owned(), FlagValue::State(state));
}

fn subject(member: &Member) -> PlayerSubject<'_> {
    PlayerSubject(member)
}

fn state_at(
    manager: &RegionManager<MemoryStore>,
    at: BlockPos,
    who: Option<&dyn sunrise_worldguard::query::Subject>,
    flag: &str,
) -> Option<State> {
    manager.applicable(at).query_state(who, flag)
}

#[test]
fn load_populates_the_index_and_clears_dangling_parents() {
    let world = world();
    let parent = unit("parent", 0);
    let mut child = unit("child", 1);
    child.parent = Some(RegionId::new("parent").unwrap());
    let mut orphan = unit("orphan", 0);
    orphan.parent = Some(RegionId::new("missing").unwrap());
    let store = MemoryStore::with_regions(&world, vec![parent, child, orphan]);
    let mut manager = RegionManager::new(world.clone(), store);

    manager.load().unwrap();
    assert_eq!(manager.len(), 3);
    assert!(!manager.load_failed());
    assert!(!manager.is_dirty());
    assert_eq!(
        manager
            .get("child")
            .unwrap()
            .parent
            .as_ref()
            .map(RegionId::as_str),
        Some("parent")
    );
    assert_eq!(manager.get("orphan").unwrap().parent, None);
}

#[test]
fn a_failed_load_fails_closed_instead_of_permitting() {
    let world = world();
    let store = MemoryStore::default();
    store.fail_load.set(true);
    let mut manager = RegionManager::new(world, store);

    assert!(manager.load().is_err());
    assert!(manager.load_failed());

    let set = manager.applicable(pos(0, 0, 0));
    assert!(set.is_virtual());
    assert_eq!(
        set.query_state(None, BUILD),
        Some(State::Deny),
        "a failed load denies building"
    );
    assert_eq!(
        set.query_value(None, "deny-message"),
        Some(FlagValue::Text(FAILED_LOAD_MESSAGE.to_owned()))
    );
}

#[test]
fn disabled_regions_answer_permissively() {
    let world = world();
    let mut region = unit("region", 0);
    set_state(&mut region, MOB_SPAWNING, State::Deny);
    let store = MemoryStore::with_regions(&world, vec![region]);
    let mut manager = RegionManager::new(world, store);
    manager.load().unwrap();
    manager.set_regions_enabled(false);
    assert!(!manager.regions_enabled());

    let set = manager.applicable(pos(0, 0, 0));
    assert!(set.is_virtual());
    assert_eq!(
        set.query_state(None, MOB_SPAWNING),
        Some(State::Allow),
        "the region's DENY is ignored while the system is disabled"
    );
    assert_eq!(set.query_state(None, BUILD), Some(State::Deny));
}

#[test]
fn add_update_and_remove_track_dirty_state() {
    let world = world();
    let mut manager = RegionManager::new(world, MemoryStore::default());
    assert!(!manager.is_dirty());

    manager.add(unit("a", 0)).unwrap();
    assert!(manager.is_dirty());
    assert!(manager.has("a"));

    manager.update("a", |region| region.priority = 5).unwrap();
    assert_eq!(manager.get("a").unwrap().priority, 5);

    manager.set_priority("a", 7).unwrap();
    assert_eq!(manager.get("a").unwrap().priority, 7);

    let removed = manager
        .remove("a", RemovalStrategy::RemoveChildren)
        .unwrap();
    assert_eq!(removed.len(), 1);
    assert!(manager.is_empty());

    assert!(manager.update("missing", |_| {}).is_err());
}

#[test]
fn save_if_dirty_only_saves_changes() {
    let world = world();
    let store = MemoryStore::default();
    let mut manager = RegionManager::new(world.clone(), store);

    assert!(!manager.save_if_dirty().unwrap());

    manager.add(unit("a", 0)).unwrap();
    assert!(manager.save_if_dirty().unwrap());
    assert!(!manager.is_dirty());
    assert!(!manager.save_if_dirty().unwrap());

    // The saved region is readable back through the store and survives a reload.
    let mut reloaded = RegionManager::new(world.clone(), manager.store().clone_shim());
    reloaded.load().unwrap();
    assert!(reloaded.has("a"));
}

/// The store is not `Clone`, so the reload test above needs a view of the same
/// data. Kept as a tiny helper instead of making every store cloneable.
impl MemoryStore {
    fn clone_shim(&self) -> Self {
        let store = Self::default();
        *store.data.borrow_mut() = self.data.borrow().clone();
        store
    }
}

#[test]
fn save_failures_keep_the_manager_dirty() {
    let world = world();
    let store = MemoryStore::default();
    let mut manager = RegionManager::new(world, store);
    manager.add(unit("a", 0)).unwrap();
    manager.store().fail_save.set(true);
    assert!(manager.save().is_err());
    assert!(manager.is_dirty());
}

#[test]
fn removal_strategies_choose_the_children_fate() {
    let world = world();
    let mut manager = RegionManager::new(world, MemoryStore::default());
    manager.add(unit("parent", 0)).unwrap();
    let mut child = unit("child", 0);
    child.parent = Some(RegionId::new("parent").unwrap());
    manager.add(child.clone()).unwrap();
    let mut grandchild = unit("grandchild", 0);
    grandchild.parent = Some(RegionId::new("child").unwrap());
    manager.add(grandchild).unwrap();

    let removed = manager
        .remove("parent", RemovalStrategy::RemoveChildren)
        .unwrap();
    let ids: Vec<&str> = removed.iter().map(|region| region.id.as_str()).collect();
    assert_eq!(ids, ["child", "grandchild", "parent"]);
    assert!(manager.is_empty());

    manager.add(unit("parent", 0)).unwrap();
    manager.add(child).unwrap();
    let removed = manager
        .remove("parent", RemovalStrategy::UnremoveChildren)
        .unwrap();
    assert_eq!(removed.len(), 1);
    assert!(manager.has("child"));
    assert_eq!(manager.get("child").unwrap().parent, None);
}

#[test]
fn set_parent_rejects_cycles_and_unknown_regions() {
    let world = world();
    let mut manager = RegionManager::new(world, MemoryStore::default());
    manager.add(unit("a", 0)).unwrap();
    manager.add(unit("b", 0)).unwrap();
    manager.add(unit("c", 0)).unwrap();

    manager.set_parent("a", Some("b")).unwrap();
    manager.set_parent("b", Some("c")).unwrap();

    assert!(matches!(
        manager.set_parent("c", Some("a")),
        Err(Error::CircularInheritance { .. })
    ));
    assert!(matches!(
        manager.set_parent("a", Some("a")),
        Err(Error::CircularInheritance { .. })
    ));
    assert!(matches!(
        manager.set_parent("a", Some("missing")),
        Err(Error::UnknownRegion(_))
    ));
    assert!(matches!(
        manager.set_parent("missing", Some("a")),
        Err(Error::UnknownRegion(_))
    ));

    manager.set_parent("a", None).unwrap();
    assert_eq!(manager.get("a").unwrap().parent, None);
}

#[test]
fn count_owned_by_counts_only_owned_regions() {
    let world = world();
    let mut manager = RegionManager::new(world, MemoryStore::default());
    let mut first = unit("first", 0);
    first.owners.players.insert("alice".to_owned());
    let mut second = unit("second", 0);
    second.members.players.insert("alice".to_owned());
    let mut third = unit("third", 0);
    third.owners.players.insert("bob".to_owned());
    manager.add(first).unwrap();
    manager.add(second).unwrap();
    manager.add(third).unwrap();

    assert_eq!(manager.count_owned_by(&Member::named("alice")), 1);
    assert_eq!(manager.count_owned_by(&Member::named("bob")), 1);
    assert_eq!(manager.count_owned_by(&Member::named("carol")), 0);
}

#[test]
fn a_mutation_is_visible_to_the_next_query_in_the_same_tick() {
    let world = world();
    let mut manager = RegionManager::new(world, MemoryStore::default());
    let mut region = unit("region", 0);
    set_state(&mut region, MOB_SPAWNING, State::Deny);
    manager.add(region).unwrap();

    let at = pos(0, 0, 0);
    assert_eq!(
        state_at(&manager, at, None, MOB_SPAWNING),
        Some(State::Deny)
    );

    manager
        .update("region", |region| {
            region
                .flags
                .insert(MOB_SPAWNING.to_owned(), FlagValue::State(State::Allow));
        })
        .unwrap();
    assert_eq!(
        state_at(&manager, at, None, MOB_SPAWNING),
        Some(State::Allow)
    );

    // Adding a higher-priority region also changes the containment set.
    let mut high = unit("high", 10);
    set_state(&mut high, MOB_SPAWNING, State::Deny);
    manager.add(high).unwrap();
    assert_eq!(
        state_at(&manager, at, None, MOB_SPAWNING),
        Some(State::Deny)
    );

    manager
        .remove("high", RemovalStrategy::RemoveChildren)
        .unwrap();
    assert_eq!(
        state_at(&manager, at, None, MOB_SPAWNING),
        Some(State::Allow)
    );
}

#[test]
fn applicable_to_queries_the_intersecting_set() {
    let world = world();
    let mut manager = RegionManager::new(world, MemoryStore::default());
    let mut outer = cuboid("outer", 0, pos(0, 0, 0), pos(10, 10, 10));
    set_state(&mut outer, MOB_SPAWNING, State::Deny);
    manager.add(outer).unwrap();
    let mut inner = cuboid("inner", 1, pos(2, 2, 2), pos(4, 4, 4));
    set_state(&mut inner, MOB_SPAWNING, State::Allow);
    manager.add(inner).unwrap();

    let inner = manager.get("inner").unwrap().clone();
    let set = manager.applicable_to(&inner);
    assert_eq!(set.query_state(None, MOB_SPAWNING), Some(State::Allow));
    let ids: Vec<&str> = set.regions().iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["inner", "outer"]);
}

#[test]
fn global_region_is_reachable_and_ordered_last() {
    let world = world();
    let mut manager = RegionManager::new(world, MemoryStore::default());
    manager.add(unit("region", 0)).unwrap();
    manager.add(Region::global()).unwrap();
    assert!(manager.global().is_some());
    let ids: Vec<String> = manager
        .regions()
        .into_iter()
        .map(|region| region.id.to_string())
        .collect();
    assert_eq!(ids, vec!["region", "__global__"]);
}

// ---------------------------------------------------------------------------
// RegionPriorityTest, through the manager
// ---------------------------------------------------------------------------

fn priority_manager(courtyard_priority: i32, fountain_priority: i32) -> RegionManager<MemoryStore> {
    let world = world();
    let mut manager = RegionManager::new(world, MemoryStore::default());
    manager.add(Region::global()).unwrap();
    let mut courtyard = Region::new(
        RegionId::new("courtyard").unwrap(),
        Shape::polygon(
            vec![
                IVec2::new(0, 0),
                IVec2::new(10, 0),
                IVec2::new(10, 10),
                IVec2::new(0, 10),
            ],
            0,
            10,
        )
        .unwrap(),
    );
    courtyard.priority = courtyard_priority;
    courtyard.owners.groups.insert("courtyard".to_owned());
    set_state(&mut courtyard, MOB_SPAWNING, State::Deny);
    manager.add(courtyard).unwrap();

    let mut fountain = cuboid("fountain", fountain_priority, pos(0, 0, 0), pos(5, 5, 5));
    fountain.members.groups.insert("member".to_owned());
    fountain.parent = Some(RegionId::new("courtyard").unwrap());
    set_state(&mut fountain, FIRE_SPREAD, State::Deny);
    set_state(&mut fountain, MOB_SPAWNING, State::Allow);
    manager.add(fountain).unwrap();
    manager
}

#[test]
fn priority_scenarios() {
    let in_fountain = pos(2, 2, 2);
    let in_courtyard = pos(7, 7, 7);

    let manager = priority_manager(0, 0);
    assert_eq!(
        state_at(&manager, in_courtyard, None, FIRE_SPREAD),
        Some(State::Allow)
    );
    assert_eq!(
        state_at(&manager, in_courtyard, None, MOB_SPAWNING),
        Some(State::Deny)
    );
    assert_eq!(
        state_at(&manager, in_fountain, None, FIRE_SPREAD),
        Some(State::Deny)
    );
    assert_eq!(
        state_at(&manager, in_fountain, None, MOB_SPAWNING),
        Some(State::Allow)
    );

    let manager = priority_manager(5, 0);
    assert_eq!(
        state_at(&manager, in_courtyard, None, FIRE_SPREAD),
        Some(State::Allow)
    );
    assert_eq!(
        state_at(&manager, in_fountain, None, FIRE_SPREAD),
        Some(State::Deny)
    );

    let manager = priority_manager(0, 5);
    assert_eq!(
        state_at(&manager, in_courtyard, None, MOB_SPAWNING),
        Some(State::Deny)
    );
    assert_eq!(
        state_at(&manager, in_fountain, None, MOB_SPAWNING),
        Some(State::Allow)
    );
}

#[test]
fn membership_uses_the_queried_set() {
    let world = world();
    let mut manager = RegionManager::new(world, MemoryStore::default());
    let mut region = unit("region", 0);
    region.members.players.insert("alice".to_owned());
    manager.add(region).unwrap();
    let alice = Member::named("alice");
    let bob = Member::named("bob");
    let set = manager.applicable(pos(0, 0, 0));
    assert_eq!(
        set.membership(&subject(&alice)),
        sunrise_worldguard::query::Membership::Success
    );
    assert_eq!(
        set.membership(&subject(&bob)),
        sunrise_worldguard::query::Membership::Fail
    );
}

#[test]
fn save_round_trip_keeps_every_field() {
    let world = world();
    let store = MemoryStore::default();
    let mut manager = RegionManager::new(world.clone(), store);
    let mut region = unit("region", 3);
    region.parent = None;
    region.owners.players.insert("alice".to_owned());
    set_state(&mut region, BUILD, State::Deny);
    manager.add(region).unwrap();
    manager.save().unwrap();

    let saved = manager.store().region(&world, "region").unwrap();
    assert_eq!(saved.priority, 3);
    assert_eq!(saved.flag(BUILD), Some(&FlagValue::State(State::Deny)));
    assert!(saved.owners.contains_player("alice"));
}

#[test]
fn queries_never_check_bypass() {
    // The query surface has no bypass parameter at all: this test pins that a
    // non-member still gets the region's answer, so bypass can only be applied
    // by the adapter's ProtectionCheck.
    let world = world();
    let mut manager = RegionManager::new(world, MemoryStore::default());
    let mut region = unit("region", 0);
    set_state(&mut region, BUILD, State::Deny);
    manager.add(region).unwrap();
    let outsider = Member::named("outsider");
    assert!(
        !manager
            .query()
            .test_build(pos(0, 0, 0), Some(&subject(&outsider)), &[])
    );
}
