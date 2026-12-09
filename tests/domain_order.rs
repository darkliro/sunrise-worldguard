//! W1-C: domains, association and normative ordering.

use std::collections::BTreeSet;

use sunrise_worldguard::domain::{Member, OverlapAssociation, association};
use sunrise_worldguard::flag::state::Association;
use sunrise_worldguard::geom::{BlockPos, IVec2};
use sunrise_worldguard::ids::RegionId;
use sunrise_worldguard::order::{ordered, sort};
use sunrise_worldguard::region::{Domains, Region, Shape};

fn region(id: &str) -> Region {
    Region::new(
        RegionId::new(id).unwrap(),
        Shape::cuboid(BlockPos::ZERO, BlockPos::new(1, 1, 1)),
    )
}

fn child(id: &str, parent: &str) -> Region {
    let mut region = region(id);
    region.parent = Some(RegionId::new(parent).unwrap());
    region
}

fn ids(regions: &[Region]) -> Vec<&str> {
    regions.iter().map(|region| region.id.as_str()).collect()
}

#[test]
fn owner_implies_member() {
    let mut region = region("spawn");
    region.owners.players.insert("alice".to_owned());
    let alice = Member::named("Alice");
    assert_eq!(association(&region, &alice), Association::Owner);
    assert!(region.owners.contains(&alice));
    assert!(
        sunrise_worldguard::RegionGroup::Members.contains(association(&region, &alice)),
        "an owner must satisfy the members group"
    );
}

#[test]
fn domain_membership_is_a_union_of_names_uuids_and_groups() {
    let mut region = region("spawn");
    region.members.players.insert("alice".to_owned());
    region.members.unique_ids.insert(42);
    region.members.groups.insert("builders".to_owned());

    assert!(Domains::contains_player(&region.members, "ALICE"));
    assert!(Domains::contains_uuid(&region.members, 42));
    assert!(Domains::contains_group(&region.members, "builders"));
    assert!(region.members.contains(&Member::named("alice")));
    assert!(region.members.contains(&Member::new().with_unique_id(42)));
    assert!(
        region
            .members
            .contains(&Member::new().with_group("builders"))
    );
    assert!(!region.members.contains(&Member::named("bob")));
    assert_eq!(
        association(&region, &Member::new().with_unique_id(42)),
        Association::Member
    );
}

#[test]
fn region_association_distinguishes_member_from_non_member() {
    let mut region = region("spawn");
    region.members.players.insert("bob".to_owned());
    assert_eq!(
        association(&region, &Member::named("bob")),
        Association::Member
    );
    assert_eq!(
        association(&region, &Member::named("carol")),
        Association::NonMember
    );
}

#[test]
fn overlap_association_global_region_is_owner_only_with_an_empty_source() {
    let global = Region::global();

    // Upstream `getMembershipWildernessWithGlobalRegion`: the global region is
    // only OWNER when no region contains the subject.
    assert_eq!(
        OverlapAssociation::new(&[], false).association(std::slice::from_ref(&global)),
        Association::Owner
    );

    let source = [region("spawn")];
    assert_eq!(
        OverlapAssociation::new(&source, false).association(&[global]),
        Association::NonMember
    );
}

#[test]
fn overlap_association_any_owned_region_is_owner_without_max_priority() {
    let low = region("low");
    let mut high = region("high");
    high.priority = 10;
    let source = [low, high.clone()];

    assert_eq!(
        OverlapAssociation::new(&source, false).association(&[high]),
        Association::Owner
    );
}

#[test]
fn overlap_association_with_max_priority_ignores_lower_priority_regions() {
    let low = region("low");
    let mut high = region("high");
    high.priority = 10;

    let source = [low.clone(), high.clone()];
    let association = OverlapAssociation::new(&source, true);
    assert_eq!(association.association(&[high]), Association::Owner);
    assert_eq!(association.association(&[low]), Association::NonMember);
}

#[test]
fn overlap_association_walks_parents() {
    let parent = region("parent");
    let mut child = child("child", "parent");
    child.priority = 1;

    let source = [parent.clone()];
    let association = OverlapAssociation::new(&source, false);
    assert_eq!(association.association(&[child]), Association::Owner);
}

#[test]
fn ordering_puts_higher_priority_first() {
    let mut low = region("low");
    low.priority = -5;
    let mut high = region("high");
    high.priority = 5;
    let middle = region("middle");

    let sorted = ordered([low, middle, high]);
    assert_eq!(ids(&sorted), ["high", "middle", "low"]);
}

#[test]
fn ordering_puts_children_before_parents_at_equal_priority() {
    let parent = region("parent");
    let child_region = child("child", "parent");
    let grandchild = child("grandchild", "child");
    let sibling = child("sibling", "parent");

    let sorted = ordered([parent, child_region, grandchild, sibling]);
    let position = |id: &str| ids(&sorted).iter().position(|other| *other == id).unwrap();

    assert!(position("grandchild") < position("child"));
    assert!(position("child") < position("parent"));
    assert!(position("sibling") < position("parent"));
}

#[test]
fn a_higher_priority_parent_comes_before_its_child() {
    // Upstream sorts by descending priority after the chain walk, so priority
    // wins over inheritance. `FlagValueCalculatorTest` pins the resolution
    // answers that follow from it.
    let mut parent = region("parent");
    parent.priority = 10;
    let mut child = child("child", "parent");
    child.priority = 0;

    let sorted = ordered([parent, child]);
    assert_eq!(ids(&sorted), ["parent", "child"]);
}

#[test]
fn ordering_is_deterministic_across_input_orders() {
    let mut a = region("a");
    a.priority = 1;
    let b = region("b");
    let c = child("c", "b");
    let d = child("d", "c");

    let forward = ordered([a.clone(), b.clone(), c.clone(), d.clone()]);
    let backward = ordered([d, c, b, a]);
    assert_eq!(ids(&forward), ids(&backward));
}

#[test]
fn ordering_drops_duplicate_ids() {
    let mut regions = vec![region("a"), region("a")];
    sort(&mut regions);
    assert_eq!(ids(&regions), ["a"]);
}

/// A fixed-seed property test: at equal priority no parent precedes its child.
#[test]
fn property_no_equal_priority_parent_precedes_its_child() {
    let mut seed = 0x5eed_1234_u64;
    for _ in 0..40 {
        let count = 2 + (next(&mut seed) % 30) as usize;
        let mut regions = Vec::with_capacity(count);
        for index in 0..count {
            let id = format!("r{index}");
            let mut region = region(&id);
            region.priority = (next(&mut seed) % 21) as i32 - 10;
            if index > 0 {
                let parent = (next(&mut seed) as usize) % index;
                region.parent = Some(RegionId::new(format!("r{parent}")).unwrap());
            }
            regions.push(region);
        }

        let sorted = ordered(regions);
        let positions: std::collections::BTreeMap<&str, usize> = sorted
            .iter()
            .enumerate()
            .map(|(index, region)| (region.id.as_str(), index))
            .collect();

        for region in &sorted {
            let mut current = region.parent.as_ref();
            while let Some(parent) = current {
                let parent_region = sorted.iter().find(|other| &other.id == parent);
                if let Some(parent_region) = parent_region
                    && parent_region.effective_priority() == region.effective_priority()
                {
                    assert!(
                        positions[region.id.as_str()] < positions[parent_region.id.as_str()],
                        "equal-priority parent {parent} precedes child {} in {:?}",
                        region.id,
                        ids(&sorted)
                    );
                }
                current = parent_region.and_then(|other| other.parent.as_ref());
            }
        }
    }
}

fn next(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    *state >> 33
}

#[test]
fn global_region_sorts_below_everything() {
    let mut global = Region::global();
    global.priority = 100;
    let mut low = region("low");
    low.priority = -100;

    let sorted = ordered([global, low]);
    assert_eq!(ids(&sorted), ["low", "__global__"]);
}

#[test]
fn polygon_regions_keep_their_points() {
    let points = vec![IVec2::ZERO, IVec2::new(2, 0), IVec2::new(0, 2)];
    let mut region = Region::new(
        RegionId::new("poly").unwrap(),
        Shape::polygon(points.clone(), 0, 10).unwrap(),
    );
    region.priority = 3;
    let sorted = ordered([region]);
    assert_eq!(sorted[0].shape.points(), points.as_slice());
}

#[test]
fn domains_default_to_empty_sets() {
    let domains = Domains::default();
    assert!(domains.is_empty());
    assert!(!domains.contains(&Member::named("alice")));
    let groups: BTreeSet<String> = BTreeSet::new();
    assert!(groups.is_empty());
}
