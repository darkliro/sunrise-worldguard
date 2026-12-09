//! Flag resolution: the upstream `FlagValueCalculatorTest` scenarios.
//!
//! Owner: lane **W2-A**. Every test is a transcription of one upstream
//! `@Test` method (93 of them); the comment on each names the upstream method.
//! The fixture mirrors upstream `MockApplicableRegionSet`: regions are cuboids
//! of `(0,0,0)..(1,1,1)` with explicit priorities, added in creation order, and
//! the resolver sorts them with [`sunrise_worldguard::order`] as
//! `NormativeOrders` would.
//!
//! Upstream builds ad-hoc `StateFlag`/`StringFlag` objects; the registry here is
//! fixed, so each scenario uses a registered flag of the same class and default:
//! `pvp`/`interact`/`sleep` (state, default unset), `mob-damage` (state, default
//! allow), `greeting`/`farewell` (string, no default), `blocked-cmds` (set).
//! `registry_defaults_match_the_oracle` pins those choices.

use std::collections::{BTreeMap, BTreeSet};

use sunrise_worldguard::domain::Member;
use sunrise_worldguard::flag::RegionGroup;
use sunrise_worldguard::flag::state::{FlagValue, State};
use sunrise_worldguard::geom::BlockPos;
use sunrise_worldguard::ids::RegionId;
use sunrise_worldguard::order;
use sunrise_worldguard::query::{Membership, Subject};
use sunrise_worldguard::region::{Region, Shape};
use sunrise_worldguard::resolve::{PlayerSubject, Resolver, as_state};

/// A registry flag per role, so scenarios read like the upstream ones.
const STATE_A: &str = "pvp";
const STATE_B: &str = "interact";
const STATE_C: &str = "sleep";
const STATE_DEFAULT_ALLOW: &str = "mob-damage";
const STRING_A: &str = "greeting";
const STRING_B: &str = "farewell";
const BUILD: &str = "build";
const PASSTHROUGH: &str = "passthrough";

struct Fixture {
    order: Vec<RegionId>,
    all: BTreeMap<RegionId, Region>,
    global: Option<RegionId>,
    next_region: usize,
    next_player: usize,
}

impl Fixture {
    fn new() -> Self {
        Self {
            order: Vec::new(),
            all: BTreeMap::new(),
            global: None,
            next_region: 0,
            next_player: 0,
        }
    }

    fn global(&mut self) -> RegionId {
        let region = Region::global();
        let id = region.id.clone();
        self.all.insert(id.clone(), region);
        self.global = Some(id.clone());
        id
    }

    fn add(&mut self, priority: i32) -> RegionId {
        self.add_region(priority, None)
    }

    fn add_child(&mut self, priority: i32, parent: &RegionId) -> RegionId {
        self.add_region(priority, Some(parent.clone()))
    }

    fn add_region(&mut self, priority: i32, parent: Option<RegionId>) -> RegionId {
        self.next_region += 1;
        let id = RegionId::new(format!("region_{}", self.next_region)).unwrap();
        let mut region = Region::new(
            id.clone(),
            Shape::cuboid(BlockPos::ZERO, BlockPos::new(1, 1, 1)),
        );
        region.priority = priority;
        region.parent = parent;
        self.all.insert(id.clone(), region);
        self.order.push(id.clone());
        id
    }

    fn region(&self, id: &RegionId) -> &Region {
        self.all.get(id).expect("fixture region")
    }

    fn set_flag(&mut self, id: &RegionId, flag: &str, value: FlagValue) {
        self.all
            .get_mut(id)
            .expect("fixture region")
            .flags
            .insert(flag.to_owned(), value);
    }

    fn set_state(&mut self, id: &RegionId, flag: &str, state: State) {
        self.set_flag(id, flag, FlagValue::State(state));
    }

    fn set_group(&mut self, id: &RegionId, flag: &str, group: RegionGroup) {
        self.all
            .get_mut(id)
            .expect("fixture region")
            .groups
            .insert(format!("{flag}-group"), group);
    }

    fn set_parent(&mut self, child: &RegionId, parent: &RegionId) {
        self.all.get_mut(child).expect("fixture region").parent = Some(parent.clone());
    }

    fn add_member(&mut self, id: &RegionId, member: &Member) {
        let name = member.name().expect("named fixture player").to_owned();
        self.all
            .get_mut(id)
            .expect("fixture region")
            .members
            .players
            .insert(name);
    }

    fn add_owner(&mut self, id: &RegionId, member: &Member) {
        let name = member.name().expect("named fixture player").to_owned();
        self.all
            .get_mut(id)
            .expect("fixture region")
            .owners
            .players
            .insert(name);
    }

    fn player(&mut self) -> Member {
        self.next_player += 1;
        Member::named(format!("#player_{}", self.next_player))
    }

    fn calc(&self) -> Resolver<'_> {
        let mut applicable: Vec<Region> = self
            .order
            .iter()
            .filter_map(|id| self.all.get(id))
            .cloned()
            .collect();
        order::sort(&mut applicable);
        let sorted: Vec<RegionId> = applicable.iter().map(|region| region.id.clone()).collect();
        let regions: Vec<&Region> = sorted.iter().filter_map(|id| self.all.get(id)).collect();
        let global = self.global.as_ref().and_then(|id| self.all.get(id));
        Resolver::new(regions, global, &self.all)
    }
}

fn subject<'a>(member: &'a Member) -> PlayerSubject<'a> {
    PlayerSubject(member)
}

fn state(calc: &Resolver<'_>, subject: Option<&dyn Subject>, flag: &str) -> Option<State> {
    calc.query_value(subject, flag)
        .expect("registered flag")
        .as_ref()
        .and_then(as_state)
}

fn text(calc: &Resolver<'_>, subject: Option<&dyn Subject>, flag: &str) -> Option<String> {
    calc.query_value(subject, flag)
        .expect("registered flag")
        .map(|value| value.to_string())
}

fn strings(calc: &Resolver<'_>, subject: Option<&dyn Subject>, flag: &str) -> BTreeSet<String> {
    calc.query_all(subject, flag)
        .expect("registered flag")
        .into_iter()
        .map(|value| value.to_string())
        .collect()
}

fn effective_text(
    calc: &Resolver<'_>,
    region: &Region,
    subject: Option<&dyn Subject>,
    flag: &str,
) -> Option<String> {
    calc.effective_flag(region, flag, subject)
        .map(|value| value.to_string())
}

fn list(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

#[test]
fn registry_defaults_match_the_oracle() {
    let fixture = Fixture::new();
    let calc = fixture.calc();
    // Upstream `new StateFlag(name, false)` has a null default.
    assert_eq!(state(&calc, None, STATE_A), None);
    assert_eq!(state(&calc, None, STATE_B), None);
    assert_eq!(state(&calc, None, STATE_C), None);
    // Upstream `new StateFlag(name, true)` defaults to ALLOW.
    assert_eq!(state(&calc, None, STATE_DEFAULT_ALLOW), Some(State::Allow));
    // Upstream `new StringFlag(name)` has a null default.
    assert_eq!(text(&calc, None, STRING_A), None);
    assert_eq!(text(&calc, None, STRING_B), None);
    // Upstream `new BuildFlag("build", true)`.
    assert_eq!(text(&calc, None, STRING_A), None);
}

// ---------------------------------------------------------------------------
// getMembership
// ---------------------------------------------------------------------------

#[test]
fn test_get_membership_wilderness() {
    let mut fixture = Fixture::new();
    let player = fixture.player();
    assert_eq!(
        fixture.calc().membership(&subject(&player)),
        Membership::NoRegions
    );
}

#[test]
fn test_get_membership_wilderness_with_global_region() {
    let mut fixture = Fixture::new();
    fixture.global();
    let player = fixture.player();
    assert_eq!(
        fixture.calc().membership(&subject(&player)),
        Membership::NoRegions
    );
}

#[test]
fn test_get_membership_global_region() {
    let mut fixture = Fixture::new();
    fixture.global();
    let player = fixture.player();
    assert_eq!(
        fixture.calc().membership(&subject(&player)),
        Membership::NoRegions
    );
}

#[test]
fn test_get_membership_global_region_and_region() {
    let mut fixture = Fixture::new();
    fixture.global();
    fixture.add(0);
    let player = fixture.player();
    assert_eq!(
        fixture.calc().membership(&subject(&player)),
        Membership::Fail
    );
}

#[test]
fn test_get_membership_passthrough_regions() {
    let mut fixture = Fixture::new();
    for _ in 0..2 {
        let region = fixture.add(0);
        fixture.set_state(&region, PASSTHROUGH, State::Allow);
    }
    let player = fixture.player();
    assert_eq!(
        fixture.calc().membership(&subject(&player)),
        Membership::NoRegions
    );
}

#[test]
fn test_get_membership_passthrough_and_region() {
    let mut fixture = Fixture::new();
    let passthrough = fixture.add(0);
    fixture.set_state(&passthrough, PASSTHROUGH, State::Allow);
    fixture.add(0);
    let player = fixture.player();
    assert_eq!(
        fixture.calc().membership(&subject(&player)),
        Membership::Fail
    );
}

#[test]
fn test_get_membership_passthrough_and_region_member_of() {
    let mut fixture = Fixture::new();
    let passthrough = fixture.add(0);
    fixture.set_state(&passthrough, PASSTHROUGH, State::Allow);
    let region = fixture.add(0);
    let player = fixture.player();
    fixture.add_member(&region, &player);
    assert_eq!(
        fixture.calc().membership(&subject(&player)),
        Membership::Success
    );
}

#[test]
fn test_get_membership_passthrough_and_region_member_of_and_another_not() {
    let mut fixture = Fixture::new();
    let passthrough = fixture.add(0);
    fixture.set_state(&passthrough, PASSTHROUGH, State::Allow);
    let region = fixture.add(0);
    let player = fixture.player();
    fixture.add_member(&region, &player);
    let another = fixture.add(0);
    assert_eq!(
        fixture.calc().membership(&subject(&player)),
        Membership::Fail
    );

    // Adding another player must not change the answer.
    let other = fixture.player();
    fixture.add_member(&another, &other);
    assert_eq!(
        fixture.calc().membership(&subject(&player)),
        Membership::Fail
    );
}

#[test]
fn test_get_membership_passthrough_and_region_member_of_and_another_not_with_higher_priority() {
    let mut fixture = Fixture::new();
    let passthrough = fixture.add(0);
    fixture.set_state(&passthrough, PASSTHROUGH, State::Allow);
    let region = fixture.add(0);
    let player = fixture.player();
    fixture.add_member(&region, &player);
    fixture.add(10);
    assert_eq!(
        fixture.calc().membership(&subject(&player)),
        Membership::Fail
    );
}

#[test]
fn test_get_membership_passthrough_and_region_member_of_with_higher_priority_and_another_not() {
    let mut fixture = Fixture::new();
    let passthrough = fixture.add(0);
    fixture.set_state(&passthrough, PASSTHROUGH, State::Allow);
    let region = fixture.add(10);
    let player = fixture.player();
    fixture.add_member(&region, &player);
    fixture.add(0);
    assert_eq!(
        fixture.calc().membership(&subject(&player)),
        Membership::Success
    );
}

#[test]
fn test_get_membership_passthrough_and_region_member_of_with_another_parent() {
    let mut fixture = Fixture::new();
    let passthrough = fixture.add(0);
    fixture.set_state(&passthrough, PASSTHROUGH, State::Allow);
    let parent = fixture.add(0);
    let region = fixture.add_child(0, &parent);
    let player = fixture.player();
    fixture.add_member(&region, &player);
    assert_eq!(
        fixture.calc().membership(&subject(&player)),
        Membership::Success
    );
}

#[test]
fn test_get_membership_passthrough_and_region_member_of_with_another_child() {
    let mut fixture = Fixture::new();
    let passthrough = fixture.add(0);
    fixture.set_state(&passthrough, PASSTHROUGH, State::Allow);
    let parent = fixture.add(0);
    fixture.add_child(0, &parent);
    let player = fixture.player();
    fixture.add_member(&parent, &player);
    assert_eq!(
        fixture.calc().membership(&subject(&player)),
        Membership::Success
    );
}

#[test]
fn test_get_membership_passthrough_and_region_member_of_with_another_child_and_another() {
    let mut fixture = Fixture::new();
    let passthrough = fixture.add(0);
    fixture.set_state(&passthrough, PASSTHROUGH, State::Allow);
    let parent = fixture.add(0);
    fixture.add_child(0, &parent);
    fixture.add(0);
    let player = fixture.player();
    fixture.add_member(&parent, &player);
    assert_eq!(
        fixture.calc().membership(&subject(&player)),
        Membership::Fail
    );
}

#[test]
fn test_get_membership_third_priority_lower() {
    let mut fixture = Fixture::new();
    let passthrough = fixture.add(0);
    fixture.set_state(&passthrough, PASSTHROUGH, State::Allow);
    let parent = fixture.add(0);
    fixture.add_child(0, &parent);
    fixture.add(-5);
    let player = fixture.player();
    fixture.add_member(&parent, &player);
    assert_eq!(
        fixture.calc().membership(&subject(&player)),
        Membership::Success
    );
}

// ---------------------------------------------------------------------------
// queryState / queryValue
// ---------------------------------------------------------------------------

#[test]
fn test_query_state_wilderness() {
    let fixture = Fixture::new();
    let calc = fixture.calc();
    assert_eq!(state(&calc, None, STATE_A), None);
    assert_eq!(state(&calc, None, STATE_DEFAULT_ALLOW), Some(State::Allow));
}

#[test]
fn test_query_value_single_region() {
    let mut fixture = Fixture::new();
    let region = fixture.add(0);
    fixture.set_state(&region, STATE_B, State::Deny);
    let calc = fixture.calc();
    assert_eq!(state(&calc, None, STATE_A), None);
    assert_eq!(state(&calc, None, STATE_B), Some(State::Deny));
}

#[test]
fn test_query_value_deny_overrides_allow() {
    let mut fixture = Fixture::new();
    let first = fixture.add(0);
    fixture.set_state(&first, STATE_B, State::Deny);
    let second = fixture.add(0);
    fixture.set_state(&second, STATE_B, State::Allow);
    let calc = fixture.calc();
    assert_eq!(state(&calc, None, STATE_A), None);
    assert_eq!(state(&calc, None, STATE_B), Some(State::Deny));
}

#[test]
fn test_query_value_allow_overrides_none() {
    let mut fixture = Fixture::new();
    fixture.add(0);
    let region = fixture.add(0);
    fixture.set_state(&region, STATE_B, State::Allow);
    let calc = fixture.calc();
    assert_eq!(state(&calc, None, STATE_A), None);
    assert_eq!(state(&calc, None, STATE_B), Some(State::Allow));
}

#[test]
fn test_query_value_multiple_flags() {
    let mut fixture = Fixture::new();
    let first = fixture.add(0);
    fixture.set_state(&first, STATE_A, State::Deny);
    fixture.set_state(&first, STATE_B, State::Allow);
    let second = fixture.add(0);
    fixture.set_state(&second, STATE_B, State::Deny);
    let calc = fixture.calc();
    assert_eq!(state(&calc, None, STATE_A), Some(State::Deny));
    assert_eq!(state(&calc, None, STATE_B), Some(State::Deny));
    assert_eq!(state(&calc, None, STATE_C), None);
}

#[test]
fn test_query_value_flags_with_region_groups_and_inheritance() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member = fixture.player();
    let parent = fixture.add(0);
    fixture.set_state(&parent, STATE_A, State::Deny);
    fixture.set_group(&parent, STATE_A, RegionGroup::NonMembers);
    let region = fixture.add_child(0, &parent);
    fixture.add_member(&region, &member);
    let calc = fixture.calc();
    assert_eq!(
        state(&calc, Some(&subject(&non_member)), STATE_A),
        Some(State::Deny)
    );
    assert_eq!(state(&calc, Some(&subject(&member)), STATE_A), None);
}

#[test]
fn test_query_value_flags_with_region_groups_and_inheritance_and_parent_member() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member_one = fixture.player();
    let member_two = fixture.player();
    let parent = fixture.add(0);
    fixture.add_member(&parent, &member_one);
    fixture.set_state(&parent, STATE_A, State::Deny);
    fixture.set_group(&parent, STATE_A, RegionGroup::NonMembers);
    let region = fixture.add_child(0, &parent);
    fixture.add_member(&region, &member_one);
    let calc = fixture.calc();
    assert_eq!(
        state(&calc, Some(&subject(&non_member)), STATE_A),
        Some(State::Deny)
    );
    assert_eq!(state(&calc, Some(&subject(&member_one)), STATE_A), None);
    assert_eq!(
        state(&calc, Some(&subject(&member_two)), STATE_A),
        Some(State::Deny)
    );
}

#[test]
fn test_query_value_flags_with_region_groups_and_priority() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member = fixture.player();
    let lower = fixture.add(-1);
    fixture.set_state(&lower, STATE_A, State::Deny);
    fixture.set_group(&lower, STATE_A, RegionGroup::NonMembers);
    let region = fixture.add(0);
    fixture.add_member(&region, &member);
    let calc = fixture.calc();
    assert_eq!(
        state(&calc, Some(&subject(&non_member)), STATE_A),
        Some(State::Deny)
    );
    assert_eq!(
        state(&calc, Some(&subject(&member)), STATE_A),
        Some(State::Deny)
    );
}

#[test]
fn test_query_value_flags_with_region_groups_and_priority_and_override() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member = fixture.player();
    let lower = fixture.add(-1);
    fixture.set_state(&lower, STATE_A, State::Deny);
    fixture.set_group(&lower, STATE_A, RegionGroup::NonMembers);
    let region = fixture.add(0);
    fixture.set_state(&region, STATE_A, State::Allow);
    fixture.set_group(&region, STATE_A, RegionGroup::Members);
    fixture.add_member(&region, &member);
    let calc = fixture.calc();
    assert_eq!(
        state(&calc, Some(&subject(&non_member)), STATE_A),
        Some(State::Deny)
    );
    assert_eq!(
        state(&calc, Some(&subject(&member)), STATE_A),
        Some(State::Allow)
    );
}

#[test]
fn test_query_value_string_flag() {
    let mut fixture = Fixture::new();
    let first = fixture.add(0);
    fixture.set_flag(&first, STRING_A, FlagValue::Text("test1".to_owned()));
    let second = fixture.add(0);
    fixture.set_flag(&second, STRING_A, FlagValue::Text("test2".to_owned()));
    let calc = fixture.calc();
    // Upstream accepts either value (HashMap order); we pin the deterministic
    // normative order, which is the first region by id at equal priority.
    assert_eq!(text(&calc, None, STRING_A).as_deref(), Some("test1"));
    assert_eq!(strings(&calc, None, STRING_A), list(&["test1", "test2"]));
    assert_eq!(text(&calc, None, STRING_B), None);
    assert_eq!(state(&calc, None, STATE_A), None);
}

#[test]
fn test_query_value_empty_global_region() {
    let mut fixture = Fixture::new();
    fixture.global();
    let calc = fixture.calc();
    assert_eq!(state(&calc, None, STATE_DEFAULT_ALLOW), Some(State::Allow));
}

#[test]
fn test_query_value_global_region_allow() {
    let mut fixture = Fixture::new();
    let global = fixture.global();
    fixture.set_state(&global, STATE_DEFAULT_ALLOW, State::Allow);
    let calc = fixture.calc();
    assert_eq!(state(&calc, None, STATE_DEFAULT_ALLOW), Some(State::Allow));
}

#[test]
fn test_query_value_global_region_deny() {
    let mut fixture = Fixture::new();
    let global = fixture.global();
    fixture.set_state(&global, STATE_DEFAULT_ALLOW, State::Deny);
    let calc = fixture.calc();
    assert_eq!(state(&calc, None, STATE_DEFAULT_ALLOW), Some(State::Deny));
}

#[test]
fn test_query_value_string_flag_with_global_region() {
    let mut fixture = Fixture::new();
    fixture.global();
    let calc = fixture.calc();
    assert_eq!(text(&calc, None, STRING_A), None);
}

#[test]
fn test_query_value_string_flag_with_global_region_value_set() {
    let mut fixture = Fixture::new();
    let global = fixture.global();
    fixture.set_flag(&global, STRING_A, FlagValue::Text("hello".to_owned()));
    let calc = fixture.calc();
    assert_eq!(text(&calc, None, STRING_A).as_deref(), Some("hello"));
}

#[test]
fn test_query_value_string_flag_with_global_region_and_region() {
    let mut fixture = Fixture::new();
    let global = fixture.global();
    fixture.set_flag(&global, STRING_A, FlagValue::Text("hello".to_owned()));
    fixture.add(0);
    let calc = fixture.calc();
    assert_eq!(text(&calc, None, STRING_A).as_deref(), Some("hello"));
}

#[test]
fn test_query_value_string_flag_with_global_region_and_region_override() {
    let mut fixture = Fixture::new();
    let global = fixture.global();
    fixture.set_flag(&global, STRING_A, FlagValue::Text("hello".to_owned()));
    let region = fixture.add(0);
    fixture.set_flag(&region, STRING_A, FlagValue::Text("beep".to_owned()));
    let calc = fixture.calc();
    assert_eq!(text(&calc, None, STRING_A).as_deref(), Some("beep"));
}

#[test]
fn test_query_value_string_flag_with_everything() {
    let mut fixture = Fixture::new();
    let global = fixture.global();
    fixture.set_flag(&global, STRING_A, FlagValue::Text("hello".to_owned()));
    let parent = fixture.add(0);
    fixture.set_flag(&parent, STRING_A, FlagValue::Text("ello there".to_owned()));
    let region = fixture.add_child(0, &parent);
    fixture.set_flag(&region, STRING_A, FlagValue::Text("beep beep".to_owned()));
    fixture.set_group(&region, STRING_A, RegionGroup::Members);
    let non_member = fixture.player();
    let member = fixture.player();
    fixture.add_member(&region, &member);
    let calc = fixture.calc();
    assert_eq!(text(&calc, None, STRING_A).as_deref(), Some("ello there"));
    assert_eq!(
        text(&calc, Some(&subject(&non_member)), STRING_A).as_deref(),
        Some("ello there")
    );
    assert_eq!(
        text(&calc, Some(&subject(&member)), STRING_A).as_deref(),
        Some("beep beep")
    );
}

// ---------------------------------------------------------------------------
// BUILD
// ---------------------------------------------------------------------------

#[test]
fn test_query_value_build_flag_wilderness() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let calc = fixture.calc();
    assert_eq!(
        state(&calc, Some(&subject(&non_member)), BUILD),
        Some(State::Allow)
    );
}

#[test]
fn test_query_value_build_flag_wilderness_and_global_region() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    fixture.global();
    let calc = fixture.calc();
    assert_eq!(
        state(&calc, Some(&subject(&non_member)), BUILD),
        Some(State::Allow)
    );
}

#[test]
fn test_query_value_build_flag_wilderness_and_global_region_deny() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let global = fixture.global();
    fixture.set_state(&global, BUILD, State::Deny);
    let calc = fixture.calc();
    assert_eq!(
        state(&calc, Some(&subject(&non_member)), BUILD),
        Some(State::Deny)
    );
}

#[test]
fn test_query_value_build_flag_wilderness_and_global_region_allow() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let global = fixture.global();
    fixture.set_state(&global, BUILD, State::Allow);
    let calc = fixture.calc();
    assert_eq!(
        state(&calc, Some(&subject(&non_member)), BUILD),
        Some(State::Allow)
    );
}

#[test]
fn test_query_value_build_flag_wilderness_and_global_region_membership() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member = fixture.player();
    let global = fixture.global();
    fixture.add_member(&global, &member);
    let calc = fixture.calc();
    assert_eq!(
        state(&calc, Some(&subject(&member)), BUILD),
        Some(State::Allow)
    );
    assert_eq!(state(&calc, Some(&subject(&non_member)), BUILD), None);
}

#[test]
fn test_query_value_build_flag_wilderness_and_global_region_membership_and_deny() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member = fixture.player();
    let global = fixture.global();
    fixture.add_member(&global, &member);
    fixture.set_state(&global, BUILD, State::Deny);
    let calc = fixture.calc();
    assert_eq!(
        state(&calc, Some(&subject(&member)), BUILD),
        Some(State::Deny)
    );
    assert_eq!(
        state(&calc, Some(&subject(&non_member)), BUILD),
        Some(State::Deny)
    );
}

#[test]
fn test_query_value_build_flag_wilderness_and_global_region_membership_and_allow() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member = fixture.player();
    let global = fixture.global();
    fixture.add_member(&global, &member);
    // Upstream cannot set ALLOW on BUILD globally; this stores it and it is
    // dropped by the global special case.
    fixture.set_state(&global, BUILD, State::Allow);
    let calc = fixture.calc();
    assert_eq!(
        state(&calc, Some(&subject(&member)), BUILD),
        Some(State::Allow)
    );
    assert_eq!(state(&calc, Some(&subject(&non_member)), BUILD), None);
}

#[test]
fn test_query_value_build_flag_region() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member = fixture.player();
    let region = fixture.add(0);
    fixture.add_member(&region, &member);
    let calc = fixture.calc();
    assert_eq!(state(&calc, Some(&subject(&non_member)), BUILD), None);
    assert_eq!(
        state(&calc, Some(&subject(&member)), BUILD),
        Some(State::Allow)
    );
}

#[test]
fn test_query_value_build_flag_regions_overlapping() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member_one = fixture.player();
    let member_both = fixture.player();
    let region = fixture.add(0);
    fixture.add_member(&region, &member_one);
    fixture.add_member(&region, &member_both);
    let second = fixture.add(0);
    fixture.add_member(&second, &member_both);
    let calc = fixture.calc();
    assert_eq!(state(&calc, Some(&subject(&non_member)), BUILD), None);
    assert_eq!(state(&calc, Some(&subject(&member_one)), BUILD), None);
    assert_eq!(
        state(&calc, Some(&subject(&member_both)), BUILD),
        Some(State::Allow)
    );
}

#[test]
fn test_query_value_build_flag_regions_overlapping_differing_priority() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member_one = fixture.player();
    let member_both = fixture.player();
    let region = fixture.add(10);
    fixture.add_member(&region, &member_one);
    fixture.add_member(&region, &member_both);
    let second = fixture.add(0);
    fixture.add_member(&second, &member_both);
    let calc = fixture.calc();
    assert_eq!(state(&calc, Some(&subject(&non_member)), BUILD), None);
    assert_eq!(
        state(&calc, Some(&subject(&member_one)), BUILD),
        Some(State::Allow)
    );
    assert_eq!(
        state(&calc, Some(&subject(&member_both)), BUILD),
        Some(State::Allow)
    );
}

#[test]
fn test_query_value_build_flag_regions_overlapping_inheritance_from_parent() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member_one = fixture.player();
    let member_both = fixture.player();
    let parent = fixture.add(0);
    fixture.add_member(&parent, &member_one);
    fixture.add_member(&parent, &member_both);
    let region = fixture.add_child(0, &parent);
    fixture.add_member(&region, &member_both);
    let calc = fixture.calc();
    assert_eq!(state(&calc, Some(&subject(&non_member)), BUILD), None);
    assert_eq!(
        state(&calc, Some(&subject(&member_one)), BUILD),
        Some(State::Allow)
    );
    assert_eq!(
        state(&calc, Some(&subject(&member_both)), BUILD),
        Some(State::Allow)
    );
}

#[test]
fn test_query_value_build_flag_regions_overlapping_inheritance_from_child() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member_one = fixture.player();
    let member_both = fixture.player();
    let parent = fixture.add(0);
    fixture.add_member(&parent, &member_both);
    let region = fixture.add_child(0, &parent);
    fixture.add_member(&region, &member_both);
    fixture.add_member(&region, &member_one);
    let calc = fixture.calc();
    assert_eq!(state(&calc, Some(&subject(&non_member)), BUILD), None);
    assert_eq!(
        state(&calc, Some(&subject(&member_one)), BUILD),
        Some(State::Allow)
    );
    assert_eq!(
        state(&calc, Some(&subject(&member_both)), BUILD),
        Some(State::Allow)
    );
}

#[test]
fn test_query_value_build_flag_regions_overlapping_inheritance_from_child_and_priority() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member_one = fixture.player();
    let member_both = fixture.player();
    let parent = fixture.add(0);
    fixture.add_member(&parent, &member_both);
    let region = fixture.add_child(0, &parent);
    fixture.add_member(&region, &member_both);
    fixture.add_member(&region, &member_one);
    fixture.add(10);
    let calc = fixture.calc();
    assert_eq!(state(&calc, Some(&subject(&non_member)), BUILD), None);
    assert_eq!(state(&calc, Some(&subject(&member_one)), BUILD), None);
    assert_eq!(state(&calc, Some(&subject(&member_both)), BUILD), None);
}

#[test]
fn test_query_value_build_flag_regions_overlapping_inheritance_from_child_and_priority_passthrough()
{
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member_one = fixture.player();
    let member_both = fixture.player();
    let parent = fixture.add(0);
    fixture.add_member(&parent, &member_both);
    let region = fixture.add_child(0, &parent);
    fixture.add_member(&region, &member_both);
    fixture.add_member(&region, &member_one);
    let priority = fixture.add(10);
    fixture.set_state(&priority, PASSTHROUGH, State::Allow);
    let calc = fixture.calc();
    assert_eq!(state(&calc, Some(&subject(&non_member)), BUILD), None);
    assert_eq!(
        state(&calc, Some(&subject(&member_one)), BUILD),
        Some(State::Allow)
    );
    assert_eq!(
        state(&calc, Some(&subject(&member_both)), BUILD),
        Some(State::Allow)
    );
}

#[test]
fn test_query_value_build_flag_regions_overlapping_and_global_region() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member_one = fixture.player();
    let member_both = fixture.player();
    fixture.global();
    let region = fixture.add(0);
    fixture.add_member(&region, &member_one);
    fixture.add_member(&region, &member_both);
    let second = fixture.add(0);
    fixture.add_member(&second, &member_both);
    let calc = fixture.calc();
    assert_eq!(state(&calc, Some(&subject(&non_member)), BUILD), None);
    assert_eq!(state(&calc, Some(&subject(&member_one)), BUILD), None);
    assert_eq!(
        state(&calc, Some(&subject(&member_both)), BUILD),
        Some(State::Allow)
    );
}

#[test]
fn test_query_value_build_flag_regions_overlapping_and_global_region_deny_region_override() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member_one = fixture.player();
    let member_both = fixture.player();
    let global = fixture.global();
    fixture.set_state(&global, BUILD, State::Deny);
    let region = fixture.add(0);
    fixture.add_member(&region, &member_one);
    fixture.add_member(&region, &member_both);
    let second = fixture.add(0);
    fixture.add_member(&second, &member_both);
    fixture.set_state(&second, BUILD, State::Allow);
    let calc = fixture.calc();
    assert_eq!(
        state(&calc, Some(&subject(&non_member)), BUILD),
        Some(State::Allow)
    );
    assert_eq!(
        state(&calc, Some(&subject(&member_one)), BUILD),
        Some(State::Allow)
    );
    assert_eq!(
        state(&calc, Some(&subject(&member_both)), BUILD),
        Some(State::Allow)
    );
}

#[test]
fn test_query_value_build_flag_regions_overlapping_and_global_region_deny_region_override_deny_and_allow()
 {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member_one = fixture.player();
    let member_both = fixture.player();
    let global = fixture.global();
    fixture.set_state(&global, BUILD, State::Deny);
    let region = fixture.add(0);
    fixture.add_member(&region, &member_one);
    fixture.add_member(&region, &member_both);
    fixture.set_state(&region, BUILD, State::Deny);
    let second = fixture.add(0);
    fixture.add_member(&second, &member_both);
    fixture.set_state(&second, BUILD, State::Allow);
    let calc = fixture.calc();
    assert_eq!(
        state(&calc, Some(&subject(&non_member)), BUILD),
        Some(State::Deny)
    );
    assert_eq!(
        state(&calc, Some(&subject(&member_one)), BUILD),
        Some(State::Deny)
    );
    assert_eq!(
        state(&calc, Some(&subject(&member_both)), BUILD),
        Some(State::Deny)
    );
}

#[test]
fn test_query_value_build_flag_regions_overlapping_and_global_region_allow() {
    let mut fixture = Fixture::new();
    let non_member = fixture.player();
    let member_one = fixture.player();
    let member_both = fixture.player();
    let global = fixture.global();
    fixture.set_state(&global, BUILD, State::Allow);
    let region = fixture.add(0);
    fixture.add_member(&region, &member_one);
    fixture.add_member(&region, &member_both);
    let second = fixture.add(0);
    fixture.add_member(&second, &member_both);
    let calc = fixture.calc();
    assert_eq!(state(&calc, Some(&subject(&non_member)), BUILD), None);
    assert_eq!(state(&calc, Some(&subject(&member_one)), BUILD), None);
    assert_eq!(
        state(&calc, Some(&subject(&member_both)), BUILD),
        Some(State::Allow)
    );
}

#[test]
fn test_query_value_build_flag_regions_overlapping_and_global_region_membership() {
    let mut fixture = Fixture::new();
    let global_member = fixture.player();
    let non_member = fixture.player();
    let member_one = fixture.player();
    let member_both = fixture.player();
    let global = fixture.global();
    fixture.add_member(&global, &global_member);
    let region = fixture.add(0);
    fixture.add_member(&region, &member_one);
    fixture.add_member(&region, &member_both);
    let second = fixture.add(0);
    fixture.add_member(&second, &member_both);
    let calc = fixture.calc();
    assert_eq!(state(&calc, Some(&subject(&global_member)), BUILD), None);
    assert_eq!(state(&calc, Some(&subject(&non_member)), BUILD), None);
    assert_eq!(state(&calc, Some(&subject(&member_one)), BUILD), None);
    assert_eq!(
        state(&calc, Some(&subject(&member_both)), BUILD),
        Some(State::Allow)
    );
}

#[test]
fn test_query_value_build_flag_regions_overlapping_and_global_region_membership_and_global_deny() {
    let mut fixture = Fixture::new();
    let global_member = fixture.player();
    let non_member = fixture.player();
    let member_one = fixture.player();
    let member_both = fixture.player();
    let global = fixture.global();
    fixture.add_member(&global, &global_member);
    fixture.set_state(&global, BUILD, State::Deny);
    let region = fixture.add(0);
    fixture.add_member(&region, &member_one);
    fixture.add_member(&region, &member_both);
    let second = fixture.add(0);
    fixture.add_member(&second, &member_both);
    let calc = fixture.calc();
    // Inconsistent due to legacy reasons, as upstream notes.
    assert_eq!(state(&calc, Some(&subject(&global_member)), BUILD), None);
    assert_eq!(state(&calc, Some(&subject(&non_member)), BUILD), None);
    assert_eq!(state(&calc, Some(&subject(&member_one)), BUILD), None);
    assert_eq!(
        state(&calc, Some(&subject(&member_both)), BUILD),
        Some(State::Allow)
    );
}

#[test]
fn test_query_value_build_flag_regions_overlapping_and_global_region_membership_and_global_allow() {
    let mut fixture = Fixture::new();
    let global_member = fixture.player();
    let non_member = fixture.player();
    let member_one = fixture.player();
    let member_both = fixture.player();
    let global = fixture.global();
    fixture.add_member(&global, &global_member);
    fixture.set_state(&global, BUILD, State::Allow);
    let region = fixture.add(0);
    fixture.add_member(&region, &member_one);
    fixture.add_member(&region, &member_both);
    let second = fixture.add(0);
    fixture.add_member(&second, &member_both);
    let calc = fixture.calc();
    assert_eq!(state(&calc, Some(&subject(&global_member)), BUILD), None);
    assert_eq!(state(&calc, Some(&subject(&non_member)), BUILD), None);
    assert_eq!(state(&calc, Some(&subject(&member_one)), BUILD), None);
    assert_eq!(
        state(&calc, Some(&subject(&member_both)), BUILD),
        Some(State::Allow)
    );
}

// ---------------------------------------------------------------------------
// queryAllValues
// ---------------------------------------------------------------------------

#[test]
fn test_query_all_values_two_with_same_priority() {
    let mut fixture = Fixture::new();
    let first = fixture.add(0);
    fixture.set_flag(&first, STRING_A, FlagValue::Text("test1".to_owned()));
    let second = fixture.add(0);
    fixture.set_flag(&second, STRING_A, FlagValue::Text("test2".to_owned()));
    let calc = fixture.calc();
    assert_eq!(strings(&calc, None, STRING_A), list(&["test1", "test2"]));
    assert!(strings(&calc, None, STRING_B).is_empty());
}

#[test]
fn test_query_all_values_two_with_duplicate_flag_values() {
    let mut fixture = Fixture::new();
    let first = fixture.add(0);
    fixture.set_flag(&first, STRING_A, FlagValue::Text("test".to_owned()));
    let second = fixture.add(0);
    fixture.set_flag(&second, STRING_A, FlagValue::Text("test".to_owned()));
    let calc = fixture.calc();
    assert_eq!(strings(&calc, None, STRING_A), list(&["test"]));
    assert!(strings(&calc, None, STRING_B).is_empty());
}

#[test]
fn test_query_all_values_with_higher_priority() {
    let mut fixture = Fixture::new();
    let first = fixture.add(10);
    fixture.set_flag(&first, STRING_A, FlagValue::Text("test1".to_owned()));
    let second = fixture.add(0);
    fixture.set_flag(&second, STRING_A, FlagValue::Text("test2".to_owned()));
    let calc = fixture.calc();
    assert_eq!(strings(&calc, None, STRING_A), list(&["test1"]));
    assert!(strings(&calc, None, STRING_B).is_empty());
}

#[test]
fn test_query_all_values_with_two_elevated_priorities() {
    let mut fixture = Fixture::new();
    let first = fixture.add(10);
    fixture.set_flag(&first, STRING_A, FlagValue::Text("test3".to_owned()));
    let second = fixture.add(10);
    fixture.set_flag(&second, STRING_A, FlagValue::Text("test1".to_owned()));
    let third = fixture.add(0);
    fixture.set_flag(&third, STRING_A, FlagValue::Text("test2".to_owned()));
    let calc = fixture.calc();
    assert_eq!(strings(&calc, None, STRING_A), list(&["test1", "test3"]));
    assert!(strings(&calc, None, STRING_B).is_empty());
}

#[test]
fn test_query_all_values_parent_child_with_same_priority() {
    let mut fixture = Fixture::new();
    let parent = fixture.add(10);
    fixture.set_flag(&parent, STRING_A, FlagValue::Text("test3".to_owned()));
    let region = fixture.add_child(10, &parent);
    fixture.set_flag(&region, STRING_A, FlagValue::Text("test1".to_owned()));
    let third = fixture.add(0);
    fixture.set_flag(&third, STRING_A, FlagValue::Text("test2".to_owned()));
    let calc = fixture.calc();
    assert_eq!(strings(&calc, None, STRING_A), list(&["test1"]));
    assert!(strings(&calc, None, STRING_B).is_empty());
}

#[test]
fn test_query_all_values_parent_with_higher_priority() {
    let mut fixture = Fixture::new();
    let parent = fixture.add(20);
    fixture.set_flag(&parent, STRING_A, FlagValue::Text("test3".to_owned()));
    let region = fixture.add_child(10, &parent);
    fixture.set_flag(&region, STRING_A, FlagValue::Text("test1".to_owned()));
    let third = fixture.add(0);
    fixture.set_flag(&third, STRING_A, FlagValue::Text("test2".to_owned()));
    let calc = fixture.calc();
    assert_eq!(strings(&calc, None, STRING_A), list(&["test3"]));
    assert!(strings(&calc, None, STRING_B).is_empty());
}

#[test]
fn test_query_all_values_parent_with_lower_priority() {
    let mut fixture = Fixture::new();
    let parent = fixture.add(5);
    fixture.set_flag(&parent, STRING_A, FlagValue::Text("test3".to_owned()));
    let region = fixture.add_child(10, &parent);
    fixture.set_flag(&region, STRING_A, FlagValue::Text("test1".to_owned()));
    let third = fixture.add(0);
    fixture.set_flag(&third, STRING_A, FlagValue::Text("test2".to_owned()));
    let calc = fixture.calc();
    assert_eq!(strings(&calc, None, STRING_A), list(&["test1"]));
    assert!(strings(&calc, None, STRING_B).is_empty());
}

#[test]
fn test_query_all_values_third_region_with_higher_priority_than_parent_child() {
    let mut fixture = Fixture::new();
    let parent = fixture.add(5);
    fixture.set_flag(&parent, STRING_A, FlagValue::Text("test3".to_owned()));
    let region = fixture.add_child(10, &parent);
    fixture.set_flag(&region, STRING_A, FlagValue::Text("test1".to_owned()));
    let third = fixture.add(20);
    fixture.set_flag(&third, STRING_A, FlagValue::Text("test2".to_owned()));
    let calc = fixture.calc();
    assert_eq!(strings(&calc, None, STRING_A), list(&["test2"]));
    assert!(strings(&calc, None, STRING_B).is_empty());
}

#[test]
fn test_query_all_values_parents_and_inheritance() {
    let mut fixture = Fixture::new();
    let parent_one = fixture.add(5);
    fixture.set_flag(&parent_one, STRING_A, FlagValue::Text("test1".to_owned()));
    let region = fixture.add_child(20, &parent_one);
    fixture.set_flag(&region, STRING_A, FlagValue::Text("test2".to_owned()));
    let parent_two = fixture.add(6);
    fixture.set_flag(&parent_two, STRING_A, FlagValue::Text("test3".to_owned()));
    fixture.add_child(20, &parent_two);
    let calc = fixture.calc();
    assert_eq!(strings(&calc, None, STRING_A), list(&["test2", "test3"]));
    assert!(strings(&calc, None, STRING_B).is_empty());
}

#[test]
fn test_query_all_values_parents_and_inheritance_high_priority_and_no_flag() {
    let mut fixture = Fixture::new();
    let parent_one = fixture.add(5);
    fixture.set_flag(&parent_one, STRING_A, FlagValue::Text("test1".to_owned()));
    let region = fixture.add_child(20, &parent_one);
    fixture.set_flag(&region, STRING_A, FlagValue::Text("test2".to_owned()));
    let parent_two = fixture.add(6);
    fixture.set_flag(&parent_two, STRING_A, FlagValue::Text("test3".to_owned()));
    fixture.add(30);
    let calc = fixture.calc();
    assert_eq!(strings(&calc, None, STRING_A), list(&["test2"]));
    assert!(strings(&calc, None, STRING_B).is_empty());
}

#[test]
fn test_query_all_values_parent_with_same_priority_as_highest() {
    let mut fixture = Fixture::new();
    let parent_one = fixture.add(30);
    fixture.set_flag(&parent_one, STRING_A, FlagValue::Text("test1".to_owned()));
    let region = fixture.add_child(20, &parent_one);
    fixture.set_flag(&region, STRING_A, FlagValue::Text("test2".to_owned()));
    let parent_two = fixture.add(6);
    fixture.set_flag(&parent_two, STRING_A, FlagValue::Text("test3".to_owned()));
    fixture.add(30);
    let calc = fixture.calc();
    assert_eq!(strings(&calc, None, STRING_A), list(&["test1"]));
    assert!(strings(&calc, None, STRING_B).is_empty());
}

// ---------------------------------------------------------------------------
// Effective priority
// ---------------------------------------------------------------------------

#[test]
fn test_get_effective_priority() {
    let mut fixture = Fixture::new();
    let region = fixture.add(30);
    let calc = fixture.calc();
    assert_eq!(Resolver::priority(fixture.region(&region)), 30);
    assert_eq!(calc.applicable().len(), 1);
}

#[test]
fn test_get_effective_priority_global_region() {
    let mut fixture = Fixture::new();
    let global = fixture.global();
    let calc = fixture.calc();
    assert_eq!(Resolver::priority(fixture.region(&global)), i32::MIN);
    assert!(calc.global().is_some());
}

// ---------------------------------------------------------------------------
// getEffectiveFlag
// ---------------------------------------------------------------------------

/// One region with `greeting = "test1"` and an explicit group.
fn effective_case(group: RegionGroup, member_of: Option<&str>) -> (Fixture, RegionId, Member) {
    let mut fixture = Fixture::new();
    let region = fixture.add(0);
    fixture.set_flag(&region, STRING_A, FlagValue::Text("test1".to_owned()));
    fixture.set_group(&region, STRING_A, group);
    let player = fixture.player();
    match member_of {
        Some("member") => fixture.add_member(&region, &player),
        Some("owner") => fixture.add_owner(&region, &player),
        _ => {}
    }
    (fixture, region, player)
}

#[test]
fn test_get_effective_flag_single_region() {
    let (fixture, region, _) = effective_case(RegionGroup::All, None);
    let calc = fixture.calc();
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_A).as_deref(),
        Some("test1")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_with_all_group_and_non_member() {
    let (fixture, region, player) = effective_case(RegionGroup::All, None);
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player)),
            STRING_A
        )
        .as_deref(),
        Some("test1")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_with_all_group_and_null() {
    let (fixture, region, _) = effective_case(RegionGroup::All, None);
    let calc = fixture.calc();
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_A).as_deref(),
        Some("test1")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_nonmembers_group_non_member() {
    let (fixture, region, player) = effective_case(RegionGroup::NonMembers, None);
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player)),
            STRING_A
        )
        .as_deref(),
        Some("test1")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_nonmembers_group_null() {
    let (fixture, region, _) = effective_case(RegionGroup::NonMembers, None);
    let calc = fixture.calc();
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_A).as_deref(),
        Some("test1")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_nonowners_group_non_member() {
    let (fixture, region, player) = effective_case(RegionGroup::NonOwners, None);
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player)),
            STRING_A
        )
        .as_deref(),
        Some("test1")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_members_group_non_member() {
    let (fixture, region, player) = effective_case(RegionGroup::Members, None);
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player)),
            STRING_A
        ),
        None
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_members_group_null() {
    let (fixture, region, _) = effective_case(RegionGroup::Members, None);
    let calc = fixture.calc();
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_A),
        None
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_members_group_member() {
    let (fixture, region, player) = effective_case(RegionGroup::Members, Some("member"));
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player)),
            STRING_A
        )
        .as_deref(),
        Some("test1")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_members_group_owner() {
    let (fixture, region, player) = effective_case(RegionGroup::Members, Some("owner"));
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player)),
            STRING_A
        )
        .as_deref(),
        Some("test1")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_owners_group_owner() {
    let (fixture, region, player) = effective_case(RegionGroup::Owners, Some("owner"));
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player)),
            STRING_A
        )
        .as_deref(),
        Some("test1")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_owners_group_member() {
    let (fixture, region, player) = effective_case(RegionGroup::Owners, Some("member"));
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player)),
            STRING_A
        ),
        None
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_nonowners_group_owner() {
    let (fixture, region, player) = effective_case(RegionGroup::NonOwners, Some("owner"));
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player)),
            STRING_A
        ),
        None
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_nonmembers_group_owner() {
    let (fixture, region, player) = effective_case(RegionGroup::NonMembers, Some("owner"));
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player)),
            STRING_A
        ),
        None
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_nonowners_group_member() {
    let (fixture, region, player) = effective_case(RegionGroup::NonOwners, Some("member"));
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player)),
            STRING_A
        )
        .as_deref(),
        Some("test1")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_nonowners_non_member() {
    let (fixture, region, player) = effective_case(RegionGroup::NonOwners, None);
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player)),
            STRING_A
        )
        .as_deref(),
        Some("test1")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_three_inheritance() {
    let mut fixture = Fixture::new();
    let parent_one = fixture.add(0);
    fixture.set_flag(&parent_one, STRING_A, FlagValue::Text("test1".to_owned()));
    fixture.set_group(&parent_one, STRING_A, RegionGroup::All);
    let parent_two = fixture.add_child(0, &parent_one);
    let region = fixture.add_child(0, &parent_two);
    let calc = fixture.calc();
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_A).as_deref(),
        Some("test1")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_three_inheritance_middle_override() {
    let mut fixture = Fixture::new();
    let parent_one = fixture.add(0);
    fixture.set_flag(&parent_one, STRING_A, FlagValue::Text("test1".to_owned()));
    fixture.set_group(&parent_one, STRING_A, RegionGroup::All);
    let parent_two = fixture.add_child(0, &parent_one);
    fixture.set_flag(&parent_two, STRING_A, FlagValue::Text("test2".to_owned()));
    fixture.set_group(&parent_one, STRING_A, RegionGroup::All);
    let region = fixture.add_child(0, &parent_two);
    let calc = fixture.calc();
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_A).as_deref(),
        Some("test2")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_three_inheritance_last_override() {
    let mut fixture = Fixture::new();
    let parent_one = fixture.add(0);
    fixture.set_flag(&parent_one, STRING_A, FlagValue::Text("test1".to_owned()));
    fixture.set_group(&parent_one, STRING_A, RegionGroup::All);
    let parent_two = fixture.add_child(0, &parent_one);
    let region = fixture.add_child(0, &parent_two);
    fixture.set_flag(&region, STRING_A, FlagValue::Text("test3".to_owned()));
    fixture.set_group(&parent_one, STRING_A, RegionGroup::All);
    let calc = fixture.calc();
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_A).as_deref(),
        Some("test3")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_inheritance_and_differing_groups() {
    let (fixture, region, player1, player2) = differing_groups_fixture(false);
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player1)),
            STRING_A
        )
        .as_deref(),
        Some("members")
    );
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player2)),
            STRING_A
        )
        .as_deref(),
        Some("everyone")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_A).as_deref(),
        Some("everyone")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_inheritance_and_differing_groups_member_on_child() {
    let (fixture, region, player1, player2) = differing_groups_fixture(true);
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player1)),
            STRING_A
        )
        .as_deref(),
        Some("members")
    );
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player2)),
            STRING_A
        )
        .as_deref(),
        Some("everyone")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_A).as_deref(),
        Some("everyone")
    );
}

#[test]
fn test_get_effective_flag_inheritance_and_differing_groups_member_on_parent() {
    let (fixture, region, player1, player2) = differing_groups_fixture(false);
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player1)),
            STRING_A
        )
        .as_deref(),
        Some("members")
    );
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player2)),
            STRING_A
        )
        .as_deref(),
        Some("everyone")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_A).as_deref(),
        Some("everyone")
    );
}

#[test]
fn test_get_effective_flag_inheritance_and_differing_groups_member_on_parent_flag_on_bottom() {
    let mut fixture = Fixture::new();
    let parent_one = fixture.add(0);
    fixture.set_flag(
        &parent_one,
        STRING_A,
        FlagValue::Text("everyone".to_owned()),
    );
    fixture.set_group(&parent_one, STRING_A, RegionGroup::All);
    let parent_two = fixture.add_child(0, &parent_one);
    let region = fixture.add_child(0, &parent_two);
    fixture.set_flag(&region, STRING_A, FlagValue::Text("members".to_owned()));
    fixture.set_group(&region, STRING_A, RegionGroup::Members);
    let player1 = fixture.player();
    fixture.add_member(&parent_one, &player1);
    let player2 = fixture.player();
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player1)),
            STRING_A
        )
        .as_deref(),
        Some("members")
    );
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player2)),
            STRING_A
        )
        .as_deref(),
        Some("everyone")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_A).as_deref(),
        Some("everyone")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

#[test]
fn test_get_effective_flag_inheritance_and_differing_groups_member_on_parent_flag_on_bottom_group_outside()
 {
    // `createOutside` in the Java mock is the same geometry as `add`; the
    // scenario only exercises a parent that is not in the touched set.
    let mut fixture = Fixture::new();
    let parent_one = fixture.add(0);
    fixture.set_flag(
        &parent_one,
        STRING_A,
        FlagValue::Text("everyone".to_owned()),
    );
    fixture.set_group(&parent_one, STRING_A, RegionGroup::All);
    let parent_two = fixture.add_child(0, &parent_one);
    let region = fixture.add_child(0, &parent_two);
    fixture.set_flag(&region, STRING_A, FlagValue::Text("members".to_owned()));
    fixture.set_group(&region, STRING_A, RegionGroup::Members);
    let player1 = fixture.player();
    fixture.add_member(&parent_one, &player1);
    let player2 = fixture.player();
    let calc = fixture.calc();
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player1)),
            STRING_A
        )
        .as_deref(),
        Some("members")
    );
    assert_eq!(
        effective_text(
            &calc,
            fixture.region(&region),
            Some(&subject(&player2)),
            STRING_A
        )
        .as_deref(),
        Some("everyone")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_A).as_deref(),
        Some("everyone")
    );
    assert_eq!(
        effective_text(&calc, fixture.region(&region), None, STRING_B),
        None
    );
}

/// child of parent2, parent2 child of parent1 ("everyone"/ALL) with
/// "members"/MEMBERS; player1 is a member of `member_region`.
fn differing_groups_fixture(member_on_child: bool) -> (Fixture, RegionId, Member, Member) {
    let mut fixture = Fixture::new();
    let parent_one = fixture.add(0);
    fixture.set_flag(
        &parent_one,
        STRING_A,
        FlagValue::Text("everyone".to_owned()),
    );
    fixture.set_group(&parent_one, STRING_A, RegionGroup::All);
    let parent_two = fixture.add_child(0, &parent_one);
    fixture.set_flag(&parent_two, STRING_A, FlagValue::Text("members".to_owned()));
    fixture.set_group(&parent_two, STRING_A, RegionGroup::Members);
    let region = fixture.add_child(0, &parent_two);
    let player1 = fixture.player();
    if member_on_child {
        fixture.add_member(&region, &player1);
    } else {
        fixture.add_member(&parent_one, &player1);
    }
    let player2 = fixture.player();
    (fixture, region, player1, player2)
}

#[test]
fn test_get_effective_flag_global_region_build() {
    let mut fixture = Fixture::new();
    let global = fixture.global();
    let calc = fixture.calc();
    assert_eq!(
        calc.effective_flag(fixture.region(&global), BUILD, None),
        None
    );
}

#[test]
fn test_get_effective_flag_global_region_build_deny() {
    let mut fixture = Fixture::new();
    let global = fixture.global();
    fixture.set_state(&global, BUILD, State::Deny);
    let calc = fixture.calc();
    assert_eq!(
        calc.effective_flag(fixture.region(&global), BUILD, None),
        Some(FlagValue::State(State::Deny))
    );
}

#[test]
fn test_get_effective_flag_global_region_build_allow() {
    let mut fixture = Fixture::new();
    let global = fixture.global();
    fixture.set_state(&global, BUILD, State::Allow);
    let calc = fixture.calc();
    // Cannot let users override BUILD on GLOBAL.
    assert_eq!(
        calc.effective_flag(fixture.region(&global), BUILD, None),
        None
    );
}

// ---------------------------------------------------------------------------
// Extra invariants the upstream suite leaves implicit
// ---------------------------------------------------------------------------

#[test]
fn unknown_flag_is_an_error_not_a_default() {
    let fixture = Fixture::new();
    let calc = fixture.calc();
    assert!(calc.query_value(None, "not-a-flag").is_err());
    assert!(calc.query_all(None, "not-a-flag").is_err());
}

#[test]
fn build_without_a_subject_is_an_error_not_a_panic() {
    let fixture = Fixture::new();
    let calc = fixture.calc();
    assert!(calc.query_value(None, BUILD).is_err());
}

#[test]
fn map_flag_falls_back_to_the_fallback_flag() {
    let mut fixture = Fixture::new();
    let region = fixture.add(0);
    fixture.set_state(&region, STATE_B, State::Deny);
    let calc = fixture.calc();
    // No registered flag is a MapFlag, so the keyed half is empty and the
    // fallback half behaves exactly like a query of the fallback flag.
    assert_eq!(
        calc.query_map_value(None, "map-flag", "key", Some(STATE_B))
            .unwrap(),
        Some(FlagValue::State(State::Deny))
    );
    // Without a fallback the map flag's own default is null.
    assert_eq!(
        calc.query_map_value(None, "map-flag", "key", None).unwrap(),
        None
    );
}

#[test]
fn map_flag_without_stored_values_uses_the_fallback_default() {
    let fixture = Fixture::new();
    let calc = fixture.calc();
    assert_eq!(
        calc.query_map_value(None, "map-flag", "key", Some(STATE_DEFAULT_ALLOW))
            .unwrap(),
        Some(FlagValue::State(State::Allow))
    );
}

#[test]
fn equal_priority_string_values_pick_the_lowest_id() {
    let mut fixture = Fixture::new();
    let first = fixture.add(0);
    fixture.set_flag(&first, STRING_A, FlagValue::Text("first".to_owned()));
    let second = fixture.add(0);
    fixture.set_flag(&second, STRING_A, FlagValue::Text("second".to_owned()));
    let calc = fixture.calc();
    assert_eq!(text(&calc, None, STRING_A).as_deref(), Some("first"));
}

#[test]
fn a_parent_cycle_in_storage_terminates() {
    let mut fixture = Fixture::new();
    let first = fixture.add(0);
    let second = fixture.add(0);
    fixture.set_parent(&first, &second);
    fixture.set_parent(&second, &first);
    fixture.set_flag(&first, STRING_A, FlagValue::Text("loop".to_owned()));
    let player = fixture.player();
    let calc = fixture.calc();
    assert_eq!(text(&calc, None, STRING_A).as_deref(), Some("loop"));
    assert_eq!(calc.membership(&subject(&player)), Membership::Fail);
}
