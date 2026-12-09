//! The query surface and the query sets.
//!
//! Owner: lane **W2-B**. Transcribes upstream `ApplicableRegionSetTest` (31
//! scenarios) plus the `RegionEntryExitTest`, `RegionOverlapTest` and
//! `RegionPriorityTest` resolution scenarios, and pins the parts of the query
//! surface that upstream leaves to prose: the three `QueryOption`s agree, the
//! cache is invisible except for staleness, and the virtual sets fail closed.

use std::collections::BTreeSet;

use sunrise_worldguard::domain::Member;
use sunrise_worldguard::flag::RegionGroup;
use sunrise_worldguard::flag::state::{FlagValue, State};
use sunrise_worldguard::geom::{BlockPos, IVec2};
use sunrise_worldguard::ids::{RegionId, WorldId};
use sunrise_worldguard::index::RegionIndex;
use sunrise_worldguard::index::cache::QueryCache;
use sunrise_worldguard::index::spatial::SpatialIndex;
use sunrise_worldguard::query::ApplicableRegionSet;
use sunrise_worldguard::query::Subject;
use sunrise_worldguard::query_impl::{
    FAILED_LOAD_MESSAGE, FailedLoadRegionSet, PermissiveRegionSet, QueryOption, RegionQuery,
};
use sunrise_worldguard::region::{Region, Shape};
use sunrise_worldguard::resolve::{PlayerSubject, as_state};

const BUILD: &str = "build";
const ENTRY: &str = "entry";
const EXIT: &str = "exit";
const INVINCIBLE: &str = "invincible";
const MOB_DAMAGE: &str = "mob-damage";
const LEAF_DECAY: &str = "leaf-decay";
const RECEIVE_CHAT: &str = "receive-chat";
const SEND_CHAT: &str = "send-chat";
const MOB_SPAWNING: &str = "mob-spawning";
const FIRE_SPREAD: &str = "fire-spread";
const GREETING: &str = "greeting";
const FAREWELL: &str = "farewell";
const INTERACT: &str = "interact";
const ALLOWED_CMDS: &str = "allowed-cmds";
const BLOCKED_CMDS: &str = "blocked-cmds";

fn pos(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

/// The upstream mock's single overlapping cuboid, `(0,0,0)..(1,1,1)`.
fn unit_shape() -> Shape {
    Shape::cuboid(pos(0, 0, 0), pos(1, 1, 1))
}

struct World {
    world: WorldId,
    index: SpatialIndex,
    next: usize,
}

impl World {
    fn new() -> Self {
        Self {
            world: WorldId::new("minecraft:overworld"),
            index: SpatialIndex::new(),
            next: 0,
        }
    }

    fn add(&mut self, priority: i32) -> RegionId {
        self.next += 1;
        let id = RegionId::new(format!("region_{}", self.next)).unwrap();
        let mut region = Region::new(id.clone(), unit_shape());
        region.priority = priority;
        self.insert(region);
        id
    }

    fn add_shape(&mut self, id: &str, priority: i32, shape: Shape) -> RegionId {
        let id = RegionId::new(id).unwrap();
        let mut region = Region::new(id.clone(), shape);
        region.priority = priority;
        self.insert(region);
        id
    }

    fn global(&mut self) -> RegionId {
        let region = Region::global();
        let id = region.id.clone();
        self.insert(region);
        id
    }

    fn insert(&mut self, region: Region) {
        self.index.insert(region).unwrap();
    }

    fn update(&mut self, id: &RegionId, change: impl FnOnce(&mut Region)) {
        let mut region = self.index.get(id.as_str()).expect("region").clone();
        change(&mut region);
        self.insert(region);
    }

    fn set_state(&mut self, id: &RegionId, flag: &str, state: State) {
        self.update(id, |region| {
            region
                .flags
                .insert(flag.to_owned(), FlagValue::State(state));
        });
    }

    fn set_flag(&mut self, id: &RegionId, flag: &str, value: FlagValue) {
        self.update(id, |region| {
            region.flags.insert(flag.to_owned(), value);
        });
    }

    fn set_group(&mut self, id: &RegionId, flag: &str, group: RegionGroup) {
        self.update(id, |region| {
            region.groups.insert(format!("{flag}-group"), group);
        });
    }

    fn add_member(&mut self, id: &RegionId, member: &Member) {
        let name = member.name().expect("named player").to_owned();
        self.update(id, |region| {
            region.members.players.insert(name);
        });
    }

    fn add_owner(&mut self, id: &RegionId, member: &Member) {
        let name = member.name().expect("named player").to_owned();
        self.update(id, |region| {
            region.owners.players.insert(name);
        });
    }

    fn query(&self) -> RegionQuery<'_> {
        RegionQuery::new(&self.world, &self.index)
    }

    fn query_cached<'a>(&'a self, cache: &'a QueryCache) -> RegionQuery<'a> {
        RegionQuery::new(&self.world, &self.index).with_cache(cache)
    }

    fn region(&self, id: &RegionId) -> &Region {
        self.index.get(id.as_str()).expect("region")
    }
}

fn subject(member: &Member) -> PlayerSubject<'_> {
    PlayerSubject(member)
}

fn player(name: &str) -> Member {
    Member::named(name)
}

fn state_at(query: &RegionQuery<'_>, subject: Option<&dyn Subject>, flag: &str) -> Option<State> {
    query
        .query_value(pos(0, 0, 0), subject, flag)
        .as_ref()
        .and_then(as_state)
}

// ---------------------------------------------------------------------------
// ApplicableRegionSetTest
// ---------------------------------------------------------------------------

#[test]
fn test_wilderness_build() {
    let world = World::new();
    let player = player("alice");
    assert!(
        world
            .query()
            .test_state(pos(0, 0, 0), Some(&subject(&player)), &[BUILD])
    );
}

#[test]
fn test_wilderness_build_with_global_region() {
    let mut world = World::new();
    world.global();
    let player = player("alice");
    assert!(
        world
            .query()
            .test_state(pos(0, 0, 0), Some(&subject(&player)), &[BUILD])
    );
}

#[test]
fn test_wilderness_build_with_region() {
    let mut world = World::new();
    let member = player("alice");
    let non_member = player("bob");
    let region = world.add(0);
    world.add_member(&region, &member);
    let query = world.query();
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_wilderness_flags() {
    let world = World::new();
    let player = player("alice");
    let query = world.query();
    let at = pos(0, 0, 0);
    let subject = subject(&player);
    assert!(query.test_state(at, Some(&subject), &[MOB_DAMAGE]));
    assert!(query.test_state(at, Some(&subject), &[ENTRY]));
    assert!(query.test_state(at, Some(&subject), &[EXIT]));
    assert!(query.test_state(at, Some(&subject), &[LEAF_DECAY]));
    assert!(query.test_state(at, Some(&subject), &[RECEIVE_CHAT]));
    assert!(query.test_state(at, Some(&subject), &[SEND_CHAT]));
    assert!(!query.test_state(at, Some(&subject), &[INVINCIBLE]));
    assert!(query.test_state(at, Some(&subject), &[BUILD]));
}

#[test]
fn test_wilderness_flags_with_global_region() {
    let mut world = World::new();
    world.global();
    let player = player("alice");
    let query = world.query();
    let at = pos(0, 0, 0);
    let subject = subject(&player);
    assert!(query.test_state(at, Some(&subject), &[MOB_DAMAGE]));
    assert!(query.test_state(at, Some(&subject), &[ENTRY]));
    assert!(query.test_state(at, Some(&subject), &[EXIT]));
    assert!(query.test_state(at, Some(&subject), &[LEAF_DECAY]));
    assert!(query.test_state(at, Some(&subject), &[RECEIVE_CHAT]));
    assert!(query.test_state(at, Some(&subject), &[SEND_CHAT]));
    assert!(!query.test_state(at, Some(&subject), &[INVINCIBLE]));
    assert!(query.test_state(at, Some(&subject), &[BUILD]));
}

#[test]
fn test_flags_with_region() {
    let mut world = World::new();
    let member = player("alice");
    let non_member = player("bob");
    let region = world.add(0);
    world.add_member(&region, &member);
    let query = world.query();
    let at = pos(0, 0, 0);
    for who in [&member, &non_member] {
        let subject = subject(who);
        assert!(query.test_state(at, Some(&subject), &[MOB_DAMAGE]));
        assert!(query.test_state(at, Some(&subject), &[ENTRY]));
        assert!(query.test_state(at, Some(&subject), &[EXIT]));
        assert!(query.test_state(at, Some(&subject), &[LEAF_DECAY]));
        assert!(query.test_state(at, Some(&subject), &[RECEIVE_CHAT]));
        assert!(query.test_state(at, Some(&subject), &[SEND_CHAT]));
        assert!(!query.test_state(at, Some(&subject), &[INVINCIBLE]));
    }
    assert!(query.test_state(at, Some(&subject(&member)), &[BUILD]));
    assert!(!query.test_state(at, Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_state_flag_priority_fall_through() {
    let mut world = World::new();
    let low = world.add(0);
    world.set_state(&low, INTERACT, State::Allow);
    world.set_state(&low, GREETING, State::Deny);
    let high = world.add(1);
    world.set_state(&high, INTERACT, State::Deny);
    world.set_state(&high, FAREWELL, State::Allow);

    let query = world.query();
    let at = pos(0, 0, 0);
    assert!(!query.test_state(at, None, &[INTERACT]));
    assert!(!query.test_state(at, None, &[GREETING]));
    assert!(query.test_state(at, None, &[FAREWELL]));
}

#[test]
fn test_non_state_flag_priority_fall_through() {
    let mut world = World::new();
    let low = world.add(0);
    world.set_flag(&low, GREETING, FlagValue::Text("Beans".to_owned()));
    world.set_flag(&low, FAREWELL, FlagValue::Text("Apples".to_owned()));
    let high = world.add(1);
    world.set_flag(&high, GREETING, FlagValue::Text("Cats".to_owned()));

    let query = world.query();
    let at = pos(0, 0, 0);
    assert_eq!(
        query.query_value(at, None, GREETING),
        Some(FlagValue::Text("Cats".to_owned()))
    );
    assert_eq!(
        query.query_value(at, None, FAREWELL),
        Some(FlagValue::Text("Apples".to_owned()))
    );
}

#[test]
fn test_state_flag_multiple_priority_fall_through() {
    let mut world = World::new();
    let low = world.add(0);
    world.set_flag(&low, GREETING, FlagValue::Text("Beans".to_owned()));
    world.set_flag(&low, FAREWELL, FlagValue::Text("Apples".to_owned()));
    world.set_flag(&low, "greeting-title", FlagValue::Text("Dogs".to_owned()));
    let middle = world.add(1);
    world.set_flag(&middle, GREETING, FlagValue::Text("Cats".to_owned()));
    world.set_flag(
        &middle,
        "greeting-title",
        FlagValue::Text("Bananas".to_owned()),
    );
    let high = world.add(10);
    world.set_flag(
        &high,
        "greeting-title",
        FlagValue::Text("Strings".to_owned()),
    );

    let query = world.query();
    let at = pos(0, 0, 0);
    assert_eq!(
        query.query_value(at, None, GREETING),
        Some(FlagValue::Text("Cats".to_owned()))
    );
    assert_eq!(
        query.query_value(at, None, FAREWELL),
        Some(FlagValue::Text("Apples".to_owned()))
    );
    assert_eq!(
        query.query_value(at, None, "greeting-title"),
        Some(FlagValue::Text("Strings".to_owned()))
    );
}

#[test]
fn test_state_global_default() {
    let mut world = World::new();
    let global = world.global();
    world.set_state(&global, INTERACT, State::Allow);
    world.set_state(&global, GREETING, State::Deny);
    world.set_state(&global, MOB_DAMAGE, State::Allow);
    world.set_state(&global, FAREWELL, State::Deny);

    let query = world.query();
    let at = pos(0, 0, 0);
    assert!(query.test_state(at, None, &[INTERACT]));
    assert!(!query.test_state(at, None, &[GREETING]));
    assert!(!query.test_state(at, None, &["sleep"]));
    assert!(query.test_state(at, None, &[MOB_DAMAGE]));
    assert!(!query.test_state(at, None, &[FAREWELL]));
    assert!(query.test_state(at, None, &["creeper-explosion"]));
}

#[test]
fn test_state_global_with_regions_default() {
    let mut world = World::new();
    let global = world.global();
    world.set_state(&global, INTERACT, State::Allow);
    world.set_state(&global, GREETING, State::Deny);
    world.set_state(&global, MOB_DAMAGE, State::Allow);
    world.set_state(&global, FAREWELL, State::Deny);

    let low = world.add(0);
    world.set_state(&low, INTERACT, State::Deny);
    world.set_state(&low, GREETING, State::Deny);
    world.set_state(&low, MOB_DAMAGE, State::Deny);
    world.set_state(&low, FAREWELL, State::Deny);
    let high = world.add(1);
    world.set_state(&high, FAREWELL, State::Allow);

    let query = world.query();
    let at = pos(0, 0, 0);
    assert!(!query.test_state(at, None, &[INTERACT]));
    assert!(!query.test_state(at, None, &[GREETING]));
    assert!(!query.test_state(at, None, &["sleep"]));
    assert!(!query.test_state(at, None, &[MOB_DAMAGE]));
    assert!(query.test_state(at, None, &[FAREWELL]));
    assert!(query.test_state(at, None, &["creeper-explosion"]));
}

#[test]
fn test_build_access() {
    let mut world = World::new();
    let member = player("alice");
    let non_member = player("bob");
    let region = world.add(0);
    world.add_owner(&region, &member);
    let query = world.query();
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_build_region_priorities() {
    let mut world = World::new();
    let upper = player("upper");
    let lower = player("lower");
    let non_member = player("nobody");
    let low = world.add(0);
    world.add_owner(&low, &lower);
    let high = world.add(1);
    world.add_owner(&high, &upper);
    let query = world.query();
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&upper)), &[BUILD]));
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&lower)), &[BUILD]));
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_build_deny_flag() {
    let mut world = World::new();
    let member = player("alice");
    let non_member = player("bob");
    let region = world.add(0);
    world.add_owner(&region, &member);
    world.set_state(&region, BUILD, State::Deny);
    let query = world.query();
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_build_allow_flag() {
    let mut world = World::new();
    let member = player("alice");
    let non_member = player("bob");
    let region = world.add(0);
    world.add_owner(&region, &member);
    world.set_state(&region, BUILD, State::Allow);
    let query = world.query();
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_higher_priority_override_build_deny_flag() {
    let mut world = World::new();
    let member = player("alice");
    let non_member = player("bob");
    let low = world.add(0);
    world.add_owner(&low, &member);
    world.set_state(&low, BUILD, State::Deny);
    let high = world.add(1);
    world.set_state(&high, BUILD, State::Allow);
    let query = world.query();
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_higher_priority_unset_build_deny_flag() {
    let mut world = World::new();
    let member = player("alice");
    let non_member = player("bob");
    let low = world.add(0);
    world.add_owner(&low, &member);
    world.set_state(&low, BUILD, State::Deny);
    world.add(1);
    let query = world.query();
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_priority_disjoint_build_deny_flag_and_membership() {
    let mut world = World::new();
    let member = player("alice");
    let non_member = player("bob");
    let low = world.add(0);
    world.set_state(&low, BUILD, State::Deny);
    let high = world.add(1);
    world.add_owner(&high, &member);
    let query = world.query();
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_priority_disjoint_build_deny_flag_and_region() {
    let mut world = World::new();
    let member = player("alice");
    let non_member = player("bob");
    let low = world.add(0);
    world.set_state(&low, BUILD, State::Deny);
    world.add(1);
    let query = world.query();
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_priority_disjoint_membership_and_build_deny_flag() {
    let mut world = World::new();
    let member = player("alice");
    let non_member = player("bob");
    let low = world.add(0);
    world.add_owner(&low, &member);
    let high = world.add(1);
    world.set_state(&high, BUILD, State::Deny);
    let query = world.query();
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_no_global_region_default_build() {
    let world = World::new();
    let member = player("alice");
    let non_member = player("bob");
    let query = world.query();
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_global_region_default_build() {
    let mut world = World::new();
    world.global();
    let member = player("alice");
    let non_member = player("bob");
    let query = world.query();
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_global_region_build_flag_allow() {
    let mut world = World::new();
    let global = world.global();
    world.set_state(&global, BUILD, State::Allow);
    let member = player("alice");
    let non_member = player("bob");
    let query = world.query();
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_global_region_build_flag_deny() {
    let mut world = World::new();
    let global = world.global();
    world.set_state(&global, BUILD, State::Deny);
    let member = player("alice");
    let non_member = player("bob");
    let query = world.query();
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_global_region_build_flag_allow_with_region() {
    let mut world = World::new();
    let global = world.global();
    world.set_state(&global, BUILD, State::Allow);
    let member = player("alice");
    let non_member = player("bob");
    let region = world.add(0);
    world.add_owner(&region, &member);
    let query = world.query();
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_global_region_build_flag_deny_with_region() {
    let mut world = World::new();
    let global = world.global();
    world.set_state(&global, BUILD, State::Deny);
    let member = player("alice");
    let non_member = player("bob");
    let region = world.add(0);
    world.add_owner(&region, &member);
    let query = world.query();
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_global_region_having_ownership_build_flag_unset() {
    let mut world = World::new();
    let member = player("alice");
    let non_member = player("bob");
    let global = world.global();
    world.add_owner(&global, &member);
    let query = world.query();
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_global_region_having_ownership_build_flag_allow() {
    let mut world = World::new();
    let member = player("alice");
    let non_member = player("bob");
    let global = world.global();
    world.set_state(&global, BUILD, State::Allow);
    world.add_owner(&global, &member);
    let query = world.query();
    assert!(query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

#[test]
fn test_global_region_having_ownership_build_flag_deny() {
    let mut world = World::new();
    let member = player("alice");
    let non_member = player("bob");
    let global = world.global();
    world.set_state(&global, BUILD, State::Deny);
    world.add_owner(&global, &member);
    let query = world.query();
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&member)), &[BUILD]));
    assert!(!query.test_state(pos(0, 0, 0), Some(&subject(&non_member)), &[BUILD]));
}

/// Upstream's `CommandFilter` precedence, for the four commands the scenario
/// uses: a non-empty permitted list wins, otherwise the denied list applies.
fn command_permitted(
    permitted: Option<BTreeSet<String>>,
    denied: Option<BTreeSet<String>>,
    command: &str,
) -> bool {
    let command = command.to_lowercase();
    if let Some(permitted) = permitted
        && !permitted.is_empty()
    {
        return permitted.contains(&command);
    }
    if let Some(denied) = denied
        && !denied.is_empty()
    {
        return !denied.contains(&command);
    }
    true
}

fn commands(values: &[&str]) -> Option<BTreeSet<String>> {
    Some(values.iter().map(|value| (*value).to_owned()).collect())
}

#[test]
fn test_global_region_command_blacklist_with_region_whitelist() {
    let mut world = World::new();
    let non_member = player("alice");
    let global = world.global();
    let blocked = FlagValue::Set(
        commands(&["/deny", "/strange"])
            .unwrap()
            .into_iter()
            .map(FlagValue::Text)
            .collect(),
    );
    world.set_flag(&global, BLOCKED_CMDS, blocked);
    let region = world.add(0);
    let allowed = FlagValue::Set(
        commands(&["/permit", "/strange"])
            .unwrap()
            .into_iter()
            .map(FlagValue::Text)
            .collect(),
    );
    world.set_flag(&region, ALLOWED_CMDS, allowed);

    let query = world.query();
    let at = pos(0, 0, 0);
    let allowed = as_set(query.query_value(at, Some(&subject(&non_member)), ALLOWED_CMDS));
    let blocked = as_set(query.query_value(at, Some(&subject(&non_member)), BLOCKED_CMDS));
    assert!(command_permitted(
        allowed.clone(),
        blocked.clone(),
        "/permit"
    ));
    assert!(command_permitted(
        allowed.clone(),
        blocked.clone(),
        "/strange"
    ));
    assert!(!command_permitted(
        allowed.clone(),
        blocked.clone(),
        "/other"
    ));
    assert!(!command_permitted(allowed, blocked, "/deny"));

    // Wilderness: the region's whitelist is gone, the global blacklist stays.
    let outside = pos(500, 500, 500);
    let allowed = as_set(query.query_value(outside, Some(&subject(&non_member)), ALLOWED_CMDS));
    let blocked = as_set(query.query_value(outside, Some(&subject(&non_member)), BLOCKED_CMDS));
    assert!(command_permitted(
        allowed.clone(),
        blocked.clone(),
        "/permit"
    ));
    assert!(!command_permitted(
        allowed.clone(),
        blocked.clone(),
        "/strange"
    ));
    assert!(command_permitted(
        allowed.clone(),
        blocked.clone(),
        "/other"
    ));
    assert!(!command_permitted(allowed, blocked, "/deny"));
}

fn as_set(value: Option<FlagValue>) -> Option<BTreeSet<String>> {
    match value {
        Some(FlagValue::Set(values)) => {
            Some(values.into_iter().map(|value| value.to_string()).collect())
        }
        Some(other) => Some([other.to_string()].into_iter().collect()),
        None => None,
    }
}

#[test]
fn test_region_set_returns_null_for_unset_state() {
    let mut world = World::new();
    world.add(0);
    world.add(1);
    assert_eq!(state_at(&world.query(), None, INTERACT), None);
}

// ---------------------------------------------------------------------------
// RegionEntryExitTest
// ---------------------------------------------------------------------------

#[test]
fn test_entry_denied_to_non_members() {
    let mut world = World::new();
    let vip = player("dudu").with_group("vip");
    let builder = player("esskay").with_group("builder");
    let entry = world.add_shape("entry_rg", 0, Shape::cuboid(pos(1, 0, 1), pos(10, 255, 10)));
    world.update(&entry, |region| {
        region.members.groups.insert("vip".to_owned());
    });
    world.set_state(&entry, ENTRY, State::Deny);
    world.set_group(&entry, ENTRY, RegionGroup::NonMembers);

    let query = world.query();
    let at = pos(5, 64, 5);
    assert!(query.test_state(at, Some(&subject(&vip)), &[ENTRY]));
    assert!(!query.test_state(at, Some(&subject(&builder)), &[ENTRY]));
}

#[test]
fn test_exit_denied_to_non_owners() {
    let mut world = World::new();
    let vip = player("dudu").with_group("vip");
    let builder = player("esskay").with_group("builder");
    let exit = world.add_shape(
        "exit_rg",
        0,
        Shape::cuboid(pos(-10, 0, -10), pos(-1, 255, -1)),
    );
    world.update(&exit, |region| {
        region.owners.groups.insert("builder".to_owned());
    });
    world.set_state(&exit, EXIT, State::Deny);
    world.set_group(&exit, EXIT, RegionGroup::NonOwners);

    let query = world.query();
    let at = pos(-5, 65, -5);
    assert!(query.test_state(at, Some(&subject(&builder)), &[EXIT]));
    assert!(!query.test_state(at, Some(&subject(&vip)), &[EXIT]));
}

// ---------------------------------------------------------------------------
// RegionPriorityTest
// ---------------------------------------------------------------------------

fn priority_world(courtyard_priority: i32, fountain_priority: i32) -> World {
    let mut world = World::new();
    world.global();
    let courtyard = world.add_shape(
        "courtyard",
        courtyard_priority,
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
    world.update(&courtyard, |region| {
        region.owners.groups.insert("courtyard".to_owned());
    });
    world.set_state(&courtyard, MOB_SPAWNING, State::Deny);

    let fountain = world.add_shape(
        "fountain",
        fountain_priority,
        Shape::cuboid(pos(0, 0, 0), pos(5, 5, 5)),
    );
    world.update(&fountain, |region| {
        region.members.groups.insert("member".to_owned());
        region.parent = Some(courtyard.clone());
    });
    world.set_state(&fountain, FIRE_SPREAD, State::Deny);
    world.set_state(&fountain, MOB_SPAWNING, State::Allow);
    world
}

#[test]
fn test_priority_no_priorities() {
    let world = priority_world(0, 0);
    let query = world.query();
    let courtyard = pos(7, 7, 7);
    let fountain = pos(2, 2, 2);
    assert!(query.test_state(courtyard, None, &[FIRE_SPREAD]));
    assert!(!query.test_state(courtyard, None, &[MOB_SPAWNING]));
    assert!(!query.test_state(fountain, None, &[FIRE_SPREAD]));
    assert!(query.test_state(fountain, None, &[MOB_SPAWNING]));
}

#[test]
fn test_priority_parent_higher() {
    let world = priority_world(5, 0);
    let query = world.query();
    assert!(query.test_state(pos(7, 7, 7), None, &[FIRE_SPREAD]));
    assert!(!query.test_state(pos(2, 2, 2), None, &[FIRE_SPREAD]));
}

#[test]
fn test_priority_child_higher() {
    let world = priority_world(0, 5);
    let query = world.query();
    assert!(!query.test_state(pos(7, 7, 7), None, &[MOB_SPAWNING]));
    assert!(query.test_state(pos(2, 2, 2), None, &[MOB_SPAWNING]));
}

// ---------------------------------------------------------------------------
// RegionOverlapTest: the intersecting set
// ---------------------------------------------------------------------------

#[test]
fn overlapping_regions_are_queried_through_the_region_set() {
    let mut world = World::new();
    let outer = world.add_shape("outer", 0, Shape::cuboid(pos(0, 0, 0), pos(10, 10, 10)));
    world.set_state(&outer, MOB_SPAWNING, State::Deny);
    let inner = world.add_shape("inner", 1, Shape::cuboid(pos(2, 2, 2), pos(4, 4, 4)));
    world.set_state(&inner, MOB_SPAWNING, State::Allow);
    let lone = world.add_shape("lone", 0, Shape::cuboid(pos(100, 0, 100), pos(101, 1, 101)));

    let query = world.query();
    let set = query.applicable_to(world.region(&inner));
    let ids: Vec<&str> = set
        .regions()
        .iter()
        .map(|region| region.id.as_str())
        .collect();
    assert_eq!(ids, ["inner", "outer"]);
    assert_eq!(set.query_state(None, MOB_SPAWNING), Some(State::Allow));

    // A region that touches nothing still resolves its own flags.
    let set = query.applicable_to(world.region(&lone));
    assert_eq!(set.regions().len(), 1);
}

// ---------------------------------------------------------------------------
// QueryOption consistency and the cache
// ---------------------------------------------------------------------------

#[test]
fn all_query_options_agree() {
    let mut world = World::new();
    world.global();
    let parent = world.add_shape("parent", 0, Shape::cuboid(pos(0, 0, 0), pos(10, 10, 10)));
    world.set_state(&parent, MOB_SPAWNING, State::Deny);
    let child = world.add_shape("child", 10, Shape::cuboid(pos(20, 0, 0), pos(22, 2, 2)));
    world.update(&child, |region| region.parent = Some(parent.clone()));
    world.set_state(&child, MOB_SPAWNING, State::Allow);

    let query = world.query();
    let at = pos(21, 1, 1);
    let none = query.applicable_with(at, QueryOption::None);
    let sorted = query.applicable_with(at, QueryOption::Sort);
    let parents = query.applicable_with(at, QueryOption::ComputeParents);

    assert_eq!(none.query_state(None, MOB_SPAWNING), Some(State::Allow));
    assert_eq!(sorted.query_state(None, MOB_SPAWNING), Some(State::Allow));
    assert_eq!(parents.query_state(None, MOB_SPAWNING), Some(State::Allow));

    // NONE leaves parents out of the list; SORT orders but still leaves them
    // out; COMPUTE_PARENTS adds them.
    assert_eq!(none.regions().len(), 1);
    let sorted_ids: Vec<&str> = sorted.regions().iter().map(|r| r.id.as_str()).collect();
    assert_eq!(sorted_ids, ["child"]);
    let parent_ids: Vec<&str> = parents.regions().iter().map(|r| r.id.as_str()).collect();
    assert_eq!(parent_ids, ["child", "parent"]);
    assert!(none.global().is_some());
}

#[test]
fn cache_hits_match_uncached_queries_and_invalidate_wholesale() {
    let mut world = World::new();
    let region = world.add(0);
    world.set_state(&region, MOB_SPAWNING, State::Deny);

    let cache = QueryCache::new();
    let at = pos(0, 0, 0);
    {
        let cached = world.query_cached(&cache);
        assert_eq!(
            cached.query_state(at, None, MOB_SPAWNING),
            Some(State::Deny)
        );
        assert_eq!(
            cached.query_state(at, None, MOB_SPAWNING),
            Some(State::Deny)
        );
    }
    assert_eq!(cache.len(), 1);

    // A mutation the manager would invalidate: without invalidation the cached
    // containment set is stale, with it the new region applies.
    let extra = world.add(10);
    world.set_state(&extra, MOB_SPAWNING, State::Allow);
    {
        // Stale: the cached containment set predates the new region.
        let cached = world.query_cached(&cache);
        assert_eq!(
            cached.query_state(at, None, MOB_SPAWNING),
            Some(State::Deny)
        );
    }
    cache.invalidate_all();
    assert!(cache.is_empty());
    {
        let cached = world.query_cached(&cache);
        assert_eq!(
            cached.query_state(at, None, MOB_SPAWNING),
            Some(State::Allow)
        );
    }
}

#[test]
fn a_position_outside_every_region_is_wilderness() {
    let mut world = World::new();
    let region = world.add(0);
    world.set_state(&region, MOB_SPAWNING, State::Deny);
    let query = world.query();
    assert_eq!(
        query.query_state(pos(100, 100, 100), None, MOB_SPAWNING),
        Some(State::Allow)
    );
    assert!(query.applicable(pos(100, 100, 100)).regions().is_empty());
}

// ---------------------------------------------------------------------------
// Virtual sets
// ---------------------------------------------------------------------------

#[test]
fn permissive_set_allows_everything_but_build() {
    let set = PermissiveRegionSet::get();
    assert!(set.is_virtual());
    assert!(set.regions().is_empty());
    assert_eq!(
        set.query_value(None, BUILD),
        Some(FlagValue::State(State::Deny))
    );
    assert_eq!(
        set.query_value(None, INTERACT),
        None,
        "a state flag whose upstream default is unset answers null"
    );
    assert_eq!(
        set.query_value(None, MOB_DAMAGE),
        Some(FlagValue::State(State::Allow))
    );
    assert_eq!(set.query_value(None, GREETING), None);
    assert!(set.query_state(None, MOB_DAMAGE) == Some(State::Allow));
}

#[test]
fn failed_load_set_fails_closed_and_explains_itself() {
    let set = FailedLoadRegionSet::get();
    assert!(set.is_virtual());
    assert!(set.regions().is_empty());
    assert_eq!(
        set.query_value(None, BUILD),
        Some(FlagValue::State(State::Deny))
    );
    assert_eq!(
        set.query_value(None, "deny-message"),
        Some(FlagValue::Text(FAILED_LOAD_MESSAGE.to_owned()))
    );
    assert_eq!(
        set.query_all_values(None, "deny-message"),
        vec![FlagValue::Text(FAILED_LOAD_MESSAGE.to_owned())]
    );
    assert_eq!(set.query_state(None, BUILD), Some(State::Deny));
}

#[test]
fn map_flag_queries_use_the_fallback_default() {
    let world = World::new();
    let query = world.query();
    assert_eq!(
        query.query_map_value(pos(0, 0, 0), None, "map", "key", Some(MOB_DAMAGE)),
        Some(FlagValue::State(State::Allow))
    );
    assert_eq!(
        query.query_map_value(pos(0, 0, 0), None, "map", "key", None),
        None
    );
}

#[test]
fn test_build_has_no_implicit_subject() {
    let world = World::new();
    let query = world.query();
    // A real set answers BUILD as null without a subject; it never panics.
    assert_eq!(state_at(&query, None, BUILD), None);
    assert!(!query.test_build(pos(0, 0, 0), None, &[]));
}
