//! Domains: player names, UUIDs and groups, and the membership union.
//!
//! Owner: lane **W1-C**.
//!
//! A [`Region`] stores owners and members as [`Domains`]: three sets, exactly
//! the union upstream's `DefaultDomain` exposes. Nothing in this module talks
//! to a permission engine: group membership is resolved by the caller and
//! handed in through [`Member`], so a query stays pure.

use std::collections::BTreeSet;

use crate::flag::state::Association;
use crate::ids::RegionId;
use crate::region::{Domains, Region};

/// A player identity to test against a region domain.
///
/// Names are normalised to lowercase on construction, matching
/// `DefaultDomain.addPlayer`; groups are compared exactly, matching
/// `DefaultDomain.containsGroup`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Member {
    name: Option<String>,
    unique_id: Option<u128>,
    groups: BTreeSet<String>,
}

impl Member {
    /// A member with no identity at all.
    pub fn new() -> Self {
        Self::default()
    }

    /// A member identified by player name. The name is lowercased.
    pub fn named(name: impl Into<String>) -> Self {
        let mut member = Self::new();
        member.name = Some(name.into().to_ascii_lowercase());
        member
    }

    /// Attach a UUID.
    pub fn with_unique_id(mut self, unique_id: u128) -> Self {
        self.unique_id = Some(unique_id);
        self
    }

    /// Attach one permission group.
    pub fn with_group(mut self, group: impl Into<String>) -> Self {
        self.groups.insert(group.into());
        self
    }

    /// The normalised player name, if any.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The UUID, if any.
    pub fn unique_id(&self) -> Option<u128> {
        self.unique_id
    }

    /// The permission groups the member holds.
    pub fn groups(&self) -> &BTreeSet<String> {
        &self.groups
    }
}

impl Domains {
    /// Whether a player name is attached. The input is lowercased first.
    pub fn contains_player(&self, name: &str) -> bool {
        self.players.contains(&name.to_ascii_lowercase())
    }

    /// Whether a UUID is attached.
    pub fn contains_uuid(&self, unique_id: u128) -> bool {
        self.unique_ids.contains(&unique_id)
    }

    /// Whether a permission group is attached.
    pub fn contains_group(&self, group: &str) -> bool {
        self.groups.contains(group)
    }

    /// The union of the three sets: a name, a UUID or a held group matches.
    pub fn contains(&self, member: &Member) -> bool {
        member
            .name
            .as_deref()
            .is_some_and(|name| self.contains_player(name))
            || member.unique_id.is_some_and(|id| self.contains_uuid(id))
            || member.groups.iter().any(|group| self.contains_group(group))
    }
}

/// The association of a subject with one region.
///
/// An owner is also a member; callers rely on [`RegionGroup::Members`] to fold
/// that in, exactly as upstream does.
///
/// [`RegionGroup::Members`]: crate::flag::state::RegionGroup::Members
pub fn association(region: &Region, member: &Member) -> Association {
    if region.owners.contains(member) {
        Association::Owner
    } else if region.members.contains(member) {
        Association::Member
    } else {
        Association::NonMember
    }
}

/// Upstream's `AbstractRegionOverlapAssociation`: association of a subject with
/// a set of regions, given the regions the subject is in.
///
/// `source` is the applicable set at the subject's position. `regions` is the
/// set being queried, which may contain parent regions that `source` does not.
/// The result is `OWNER` when a queried region, or one of its ancestors, is in
/// `source`; with `use_max_priority` only regions at the highest source
/// priority count. A global region is `OWNER` only when `source` is empty.
#[derive(Clone, Copy, Debug)]
pub struct OverlapAssociation<'a> {
    source: &'a [Region],
    use_max_priority: bool,
}

impl<'a> OverlapAssociation<'a> {
    /// Build an association over the regions the subject is in.
    pub fn new(source: &'a [Region], use_max_priority: bool) -> Self {
        Self {
            source,
            use_max_priority,
        }
    }

    /// The upstream `getAssociation` answer.
    pub fn association(&self, regions: &[Region]) -> Association {
        let max_priority = self
            .source
            .iter()
            .map(|r| r.priority)
            .max()
            .unwrap_or(0)
            .max(0);

        for region in regions {
            let mut current = Some(region);
            while let Some(region) = current {
                if region.id.is_global() && self.source.is_empty() {
                    return Association::Owner;
                }

                if self.source.iter().any(|source| source.id == region.id)
                    && (!self.use_max_priority || region.priority == max_priority)
                {
                    return Association::Owner;
                }

                current = region
                    .parent
                    .as_ref()
                    .and_then(|parent| self.find(regions, parent));
            }
        }

        Association::NonMember
    }

    fn find<'b>(&'b self, regions: &'b [Region], id: &RegionId) -> Option<&'b Region> {
        regions
            .iter()
            .find(|region| &region.id == id)
            .or_else(|| self.source.iter().find(|region| &region.id == id))
    }
}
