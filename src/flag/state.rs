//! The frozen value algebra of flags.
//!
//! Three things are contracts here and are used by every lane:
//!
//! * [`State`], [`RegionGroup`], [`Association`] — the resolution vocabulary.
//! * [`FlagValue`] — the single value type a flag can hold. Storing a flag as a
//!   tagged enum (rather than one Rust type per Java class) is what lets the
//!   registry, the store and the command surface share one map type.
//! * [`Location`] — the marshalled shape of `teleport` and `spawn`, with the
//!   exact fields upstream writes.
//!
//! [`crate::flag::parse`] turns user input into these values; [`crate::resolve`]
//! turns them into answers. Neither may add a variant without a coordinated
//! change to the store and the YAML importer.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::geom::BlockPos;
use crate::ids::WorldId;

/// A `StateFlag` value. `None` is "unset", which is distinct from "deny".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// The action is permitted.
    Allow,
    /// The action is refused.
    Deny,
}

impl State {
    /// Whether this is `Allow`.
    pub fn is_allow(self) -> bool {
        matches!(self, State::Allow)
    }

    /// Whether this is `Deny`.
    pub fn is_deny(self) -> bool {
        matches!(self, State::Deny)
    }
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            State::Allow => "allow",
            State::Deny => "deny",
        })
    }
}

/// The membership of a subject in a region, or of a group of regions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Association {
    /// The subject owns the region.
    Owner,
    /// The subject is a member but not an owner.
    Member,
    /// The subject is neither.
    NonMember,
}

/// Which memberships a flag applies to.
///
/// The set is exactly upstream's: `MEMBERS` is member-or-owner, `OWNERS` is
/// owner, `NON_MEMBERS` is non-member (which includes plain members),
/// `NON_OWNERS` is member-or-non-member.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RegionGroup {
    /// Applies to members and owners.
    Members,
    /// Applies to owners only.
    Owners,
    /// Applies to anyone who is not a member or owner.
    NonMembers,
    /// Applies to everyone except owners.
    NonOwners,
    /// Applies to everyone.
    All,
    /// Applies to nobody.
    None,
}

impl RegionGroup {
    /// Whether this group contains the given association.
    pub fn contains(self, association: Association) -> bool {
        match self {
            RegionGroup::Members => {
                matches!(association, Association::Member | Association::Owner)
            }
            RegionGroup::Owners => matches!(association, Association::Owner),
            RegionGroup::NonMembers => matches!(association, Association::NonMember),
            RegionGroup::NonOwners => {
                matches!(association, Association::Member | Association::NonMember)
            }
            RegionGroup::All => true,
            RegionGroup::None => false,
        }
    }

    /// The wire name, as `/rg flag … -g <name>` accepts it.
    pub fn as_str(self) -> &'static str {
        match self {
            RegionGroup::Members => "members",
            RegionGroup::Owners => "owners",
            RegionGroup::NonMembers => "non-members",
            RegionGroup::NonOwners => "non-owners",
            RegionGroup::All => "all",
            RegionGroup::None => "none",
        }
    }

    /// Parse a wire name. Upstream matches these case-insensitively and also
    /// accepts the underscore spellings used in older configs.
    pub fn parse(input: &str) -> Option<Self> {
        let normalised = input.trim().to_ascii_lowercase().replace('_', "-");
        Some(match normalised.as_str() {
            "members" | "member" => RegionGroup::Members,
            "owners" | "owner" => RegionGroup::Owners,
            "non-members" | "nonmembers" | "nonmember" => RegionGroup::NonMembers,
            "non-owners" | "nonowners" | "nonowner" => RegionGroup::NonOwners,
            "all" => RegionGroup::All,
            "none" => RegionGroup::None,
            _ => return None,
        })
    }
}

impl fmt::Display for RegionGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A concrete block position with a viewing direction, as the location flags
/// store one.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Location {
    /// The dimension the position belongs to.
    pub world: WorldId,
    /// The exact x coordinate.
    pub x: f64,
    /// The exact y coordinate.
    pub y: f64,
    /// The exact z coordinate.
    pub z: f64,
    /// Yaw in degrees.
    pub yaw: f32,
    /// Pitch in degrees.
    pub pitch: f32,
}

impl Location {
    /// The block position this location sits in.
    pub fn block_pos(&self) -> BlockPos {
        BlockPos::new(
            self.x.floor() as i32,
            self.y.floor() as i32,
            self.z.floor() as i32,
        )
    }
}

impl PartialEq for Location {
    fn eq(&self, other: &Self) -> bool {
        self.world == other.world
            && self.x.total_cmp(&other.x).is_eq()
            && self.y.total_cmp(&other.y).is_eq()
            && self.z.total_cmp(&other.z).is_eq()
            && self.yaw.total_cmp(&other.yaw).is_eq()
            && self.pitch.total_cmp(&other.pitch).is_eq()
    }
}

impl Eq for Location {}

impl PartialOrd for Location {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Location {
    fn cmp(&self, other: &Self) -> Ordering {
        self.world
            .cmp(&other.world)
            .then(self.x.total_cmp(&other.x))
            .then(self.y.total_cmp(&other.y))
            .then(self.z.total_cmp(&other.z))
            .then(self.yaw.total_cmp(&other.yaw))
            .then(self.pitch.total_cmp(&other.pitch))
    }
}

/// The value a flag holds.
///
/// Ordered so that a flag's value set is deterministic: upstream returns "the
/// first value" for flags without a conflict strategy, and iteration order
/// there is a `HashSet` order we do not reproduce.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlagValue {
    /// A `StateFlag` value.
    State(State),
    /// A `BooleanFlag` value.
    Bool(bool),
    /// An `IntegerFlag` value.
    Int(i64),
    /// A `DoubleFlag` value.
    Float(OrderedF64),
    /// A `StringFlag` value.
    Text(String),
    /// A `SetFlag` value.
    Set(BTreeSet<FlagValue>),
    /// A `LocationFlag` value.
    Location(Location),
    /// A `VectorFlag` value.
    Vector(BlockPos),
    /// A `RegistryFlag` value: the namespaced registry id.
    Registry(String),
}

impl FlagValue {
    /// Wrap a finite-or-infinite double.
    pub fn float(value: f64) -> Self {
        FlagValue::Float(OrderedF64(value))
    }

    /// The discriminant rank used for ordering and for stable display.
    fn rank(&self) -> u8 {
        match self {
            FlagValue::State(_) => 0,
            FlagValue::Bool(_) => 1,
            FlagValue::Int(_) => 2,
            FlagValue::Float(_) => 3,
            FlagValue::Text(_) => 4,
            FlagValue::Set(_) => 5,
            FlagValue::Location(_) => 6,
            FlagValue::Vector(_) => 7,
            FlagValue::Registry(_) => 8,
        }
    }
}

impl PartialOrd for FlagValue {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FlagValue {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (FlagValue::State(a), FlagValue::State(b)) => a.cmp(b),
            (FlagValue::Bool(a), FlagValue::Bool(b)) => a.cmp(b),
            (FlagValue::Int(a), FlagValue::Int(b)) => a.cmp(b),
            (FlagValue::Float(a), FlagValue::Float(b)) => a.cmp(b),
            (FlagValue::Text(a), FlagValue::Text(b)) => a.cmp(b),
            (FlagValue::Set(a), FlagValue::Set(b)) => a.cmp(b),
            (FlagValue::Location(a), FlagValue::Location(b)) => a.cmp(b),
            (FlagValue::Vector(a), FlagValue::Vector(b)) => (a.x, a.y, a.z).cmp(&(b.x, b.y, b.z)),
            (FlagValue::Registry(a), FlagValue::Registry(b)) => a.cmp(b),
            _ => self.rank().cmp(&other.rank()),
        }
    }
}

impl fmt::Display for FlagValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FlagValue::State(state) => write!(f, "{state}"),
            FlagValue::Bool(value) => write!(f, "{value}"),
            FlagValue::Int(value) => write!(f, "{value}"),
            FlagValue::Float(value) => write!(f, "{}", value.0),
            FlagValue::Text(text) => f.write_str(text),
            FlagValue::Set(values) => {
                let mut first = true;
                for value in values {
                    if !first {
                        f.write_str(",")?;
                    }
                    first = false;
                    write!(f, "{value}")?;
                }
                Ok(())
            }
            FlagValue::Location(location) => write!(
                f,
                "{},{},{},{},{}",
                location.x, location.y, location.z, location.yaw, location.pitch
            ),
            FlagValue::Vector(vector) => write!(f, "{},{},{}", vector.x, vector.y, vector.z),
            FlagValue::Registry(id) => f.write_str(id),
        }
    }
}

/// An `f64` with the total order this crate needs for deterministic sets.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct OrderedF64(pub f64);

impl PartialEq for OrderedF64 {
    fn eq(&self, other: &Self) -> bool {
        self.0.total_cmp(&other.0).is_eq()
    }
}

impl Eq for OrderedF64 {}

impl PartialOrd for OrderedF64 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OrderedF64 {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// Combine state values: `Deny` wins outright, then `Allow`, else unset.
///
/// This is `StateFlag.combine`. Every multi-flag query folds through it, and
/// the asymmetry it creates with [`crate::resolve`]'s `test_build` is upstream
/// behaviour that must not be "cleaned up".
pub fn combine<'a>(states: impl IntoIterator<Item = &'a Option<State>>) -> Option<State> {
    let mut saw_allow = false;
    for state in states {
        match state {
            Some(State::Deny) => return Some(State::Deny),
            Some(State::Allow) => saw_allow = true,
            None => {}
        }
    }
    saw_allow.then_some(State::Allow)
}

/// Whether a combination of states permits the action: it must be `Allow` and
/// nothing may be `Deny`.
///
/// This is `StateFlag.test`.
pub fn test<'a>(states: impl IntoIterator<Item = &'a Option<State>>) -> bool {
    combine(states) == Some(State::Allow)
}

/// `Deny` becomes unset, everything else passes through.
///
/// This is `StateFlag.denyToNone`, used only by `test_build`.
pub fn deny_to_none(state: Option<State>) -> Option<State> {
    match state {
        Some(State::Deny) => None,
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deny_beats_allow_and_allow_beats_unset() {
        assert_eq!(
            combine(&[Some(State::Allow), Some(State::Deny)]),
            Some(State::Deny)
        );
        assert_eq!(combine(&[Some(State::Allow), None]), Some(State::Allow));
        assert_eq!(combine(&[None, None]), None);
        assert_eq!(combine(&[] as &[Option<State>]), None);
    }

    #[test]
    fn test_requires_allow_and_no_deny() {
        assert!(test(&[Some(State::Allow)]));
        assert!(!test(&[None]));
        assert!(!test(&[Some(State::Allow), Some(State::Deny)]));
        assert!(!test(&[Some(State::Deny)]));
    }

    #[test]
    fn deny_to_none_only_touches_deny() {
        assert_eq!(deny_to_none(Some(State::Deny)), None);
        assert_eq!(deny_to_none(Some(State::Allow)), Some(State::Allow));
        assert_eq!(deny_to_none(None), None);
    }

    #[test]
    fn region_groups_match_the_upstream_matrix() {
        use Association::*;
        let cases = [
            (RegionGroup::Members, [true, true, false]),
            (RegionGroup::Owners, [true, false, false]),
            (RegionGroup::NonMembers, [false, false, true]),
            (RegionGroup::NonOwners, [false, true, true]),
            (RegionGroup::All, [true, true, true]),
            (RegionGroup::None, [false, false, false]),
        ];
        for (group, expected) in cases {
            for (association, want) in [Owner, Member, NonMember].into_iter().zip(expected) {
                assert_eq!(
                    group.contains(association),
                    want,
                    "{group:?} contains {association:?}"
                );
            }
        }
    }

    #[test]
    fn region_group_round_trips() {
        for group in [
            RegionGroup::Members,
            RegionGroup::Owners,
            RegionGroup::NonMembers,
            RegionGroup::NonOwners,
            RegionGroup::All,
            RegionGroup::None,
        ] {
            assert_eq!(RegionGroup::parse(group.as_str()), Some(group));
        }
        assert_eq!(
            RegionGroup::parse("NonMembers"),
            Some(RegionGroup::NonMembers)
        );
        assert_eq!(
            RegionGroup::parse("non_members"),
            Some(RegionGroup::NonMembers)
        );
        assert_eq!(
            RegionGroup::parse(" NON-OWNERS "),
            Some(RegionGroup::NonOwners)
        );
        assert_eq!(RegionGroup::parse("bogus"), None);
    }

    #[test]
    fn flag_values_order_by_rank_then_payload() {
        let mut values = vec![
            FlagValue::Text("b".into()),
            FlagValue::State(State::Deny),
            FlagValue::Int(3),
            FlagValue::State(State::Allow),
        ];
        values.sort();
        assert_eq!(
            values,
            vec![
                FlagValue::State(State::Allow),
                FlagValue::State(State::Deny),
                FlagValue::Int(3),
                FlagValue::Text("b".into()),
            ]
        );
    }

    #[test]
    fn sets_display_comma_separated_and_sorted() {
        let set = FlagValue::Set(
            [FlagValue::Int(2), FlagValue::Int(1)]
                .into_iter()
                .collect::<BTreeSet<_>>(),
        );
        assert_eq!(set.to_string(), "1,2");
    }

    #[test]
    fn locations_flatten_to_the_block_they_sit_in() {
        let location = Location {
            world: WorldId::new("minecraft:overworld"),
            x: 1.0,
            y: 64.0,
            z: -1.5,
            yaw: 0.0,
            pitch: 0.0,
        };
        assert_eq!(
            location.block_pos(),
            BlockPos::new(1, 64, -2),
            "floor, not truncate"
        );
    }
}
