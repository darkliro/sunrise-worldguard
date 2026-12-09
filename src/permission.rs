//! The permission model.
//!
//! This is upstream `RegionPermissionModel`: the `may_*` predicates and the
//! two-level `worldguard.region.<action>.{own,member,}<id>` node pattern.
//! Non-player senders always pass the region pattern, exactly as upstream.
//!
//! The crate deliberately does not depend on `sunrise-permissions`. The
//! adapter implements [`PermissionLens`] over a `PermissionSubject`; this
//! module only decides which node to ask for. [`region_contexts`] produces the
//! context values the adapter feeds to the permissions crate's region
//! calculator, so a LuckPerms rule can key on the same regions the engine sees.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::{Member, association};
use crate::flag::state::Association;
use crate::ids::{RegionId, WorldId};
use crate::region::Region;

/// What the model needs from a permission subject. Implemented over
/// `sunrise_permissions::PermissionSubject` in the adapter and by test doubles.
pub trait PermissionLens {
    /// Whether the subject holds a permission node.
    fn has_permission(&self, node: &str) -> bool;

    /// Whether the subject is a player. Non-players pass every region pattern.
    fn is_player(&self) -> bool {
        true
    }

    /// The subject's name, used for the `.own`/`.member` identity test.
    fn name(&self) -> &str;

    /// The subject's UUID, when it has one.
    fn unique_id(&self) -> Option<u128> {
        None
    }

    /// The permission groups the subject holds.
    fn groups(&self) -> Vec<String> {
        Vec::new()
    }
}

/// The region identity for a permission subject.
pub fn member_of(subject: &dyn PermissionLens) -> Member {
    let mut member = Member::named(subject.name());
    if let Some(id) = subject.unique_id() {
        member = member.with_unique_id(id);
    }
    for group in subject.groups() {
        member = member.with_group(group);
    }
    member
}

/// The bypass node for a world, `worldguard.region.bypass.<world>`.
pub fn bypass_node(world: &WorldId) -> String {
    format!("worldguard.region.bypass.{}", world.as_str())
}

/// Whether a subject may bypass region protection in a world.
pub fn may_bypass(subject: &dyn PermissionLens, world: &WorldId) -> bool {
    subject.has_permission(&bypass_node(world))
}

/// The `region` and `region-owner` context values for the regions a subject is
/// inside, keyed the way the permissions crate's `RegionContext` expects.
pub fn region_contexts(
    regions: &[Region],
    subject: &dyn PermissionLens,
) -> BTreeMap<String, BTreeSet<String>> {
    let member = member_of(subject);
    let mut contexts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for region in regions {
        contexts
            .entry(String::from("region"))
            .or_default()
            .insert(region.id.as_str().to_owned());
        if association(region, &member) == Association::Owner {
            contexts
                .entry(String::from("region-owner"))
                .or_default()
                .insert(region.id.as_str().to_owned());
        }
    }
    contexts
}

/// Region permission queries for one subject.
pub struct RegionPermissionModel<'a> {
    subject: &'a dyn PermissionLens,
}

impl<'a> RegionPermissionModel<'a> {
    /// A model over a subject.
    pub fn new(subject: &'a dyn PermissionLens) -> Self {
        Self { subject }
    }

    /// Whether the subject may bypass region protection in a world.
    pub fn may_ignore_region_protection(&self, world: &WorldId) -> bool {
        may_bypass(self.subject, world)
    }

    /// `worldguard.region.load`.
    pub fn may_force_load_regions(&self) -> bool {
        self.plugin("region.load")
    }

    /// `worldguard.region.save`.
    pub fn may_force_save_regions(&self) -> bool {
        self.plugin("region.save")
    }

    /// `worldguard.region.migratedb`.
    pub fn may_migrate_region_store(&self) -> bool {
        self.plugin("region.migratedb")
    }

    /// `worldguard.region.migrateuuid`.
    pub fn may_migrate_region_names(&self) -> bool {
        self.plugin("region.migrateuuid")
    }

    /// `worldguard.region.migrateheights`.
    pub fn may_migrate_region_heights(&self) -> bool {
        self.plugin("region.migrateheights")
    }

    /// `worldguard.region.define`.
    pub fn may_define(&self) -> bool {
        self.plugin("region.define")
    }

    /// `worldguard.region.redefine`.
    pub fn may_redefine(&self, region: &Region) -> bool {
        self.pattern("redefine", region)
    }

    /// `worldguard.region.claim`.
    pub fn may_claim(&self) -> bool {
        self.plugin("region.claim")
    }

    /// `worldguard.region.unlimited`.
    pub fn may_claim_regions_unbounded(&self) -> bool {
        self.plugin("region.unlimited")
    }

    /// `worldguard.region.remove`.
    pub fn may_delete(&self, region: &Region) -> bool {
        self.pattern("remove", region)
    }

    /// `worldguard.region.setpriority`.
    pub fn may_set_priority(&self, region: &Region) -> bool {
        self.pattern("setpriority", region)
    }

    /// `worldguard.region.setparent`, for both child and parent.
    pub fn may_set_parent(&self, child: &Region, parent: Option<&Region>) -> bool {
        self.pattern("setparent", child)
            && parent.is_none_or(|parent| self.pattern("setparent", parent))
    }

    /// `worldguard.region.select`.
    pub fn may_select(&self, region: &Region) -> bool {
        self.pattern("select", region)
    }

    /// `worldguard.region.info`.
    pub fn may_lookup(&self, region: &Region) -> bool {
        self.pattern("info", region)
    }

    /// `worldguard.region.teleport`.
    pub fn may_teleport_to(&self, region: &Region) -> bool {
        self.pattern("teleport", region)
    }

    /// `worldguard.region.teleportcenter`.
    pub fn may_teleport_to_center(&self, region: &Region) -> bool {
        self.pattern("teleportcenter", region)
    }

    /// `worldguard.region.locationoverride`.
    pub fn may_override_location_flag_bounds(&self, region: &Region) -> bool {
        self.pattern("locationoverride", region)
    }

    /// `worldguard.region.list`.
    pub fn may_list(&self) -> bool {
        self.plugin("region.list")
    }

    /// `worldguard.region.list`, with the self-target `list.own` rule.
    pub fn may_list_target(&self, target: Option<&str>) -> bool {
        match target {
            Some(target) if target.eq_ignore_ascii_case(self.subject.name()) => {
                self.plugin("region.list.own")
            }
            _ => self.may_list(),
        }
    }

    /// `worldguard.region.flag.regions`.
    pub fn may_set_flag(&self, region: &Region) -> bool {
        self.pattern("flag.regions", region)
    }

    /// `worldguard.region.flag.flags.<flag>`.
    pub fn may_set_named_flag(&self, region: &Region, flag: &str) -> bool {
        self.pattern(&format!("flag.flags.{}", flag.to_ascii_lowercase()), region)
    }

    /// `worldguard.region.flag.flags.<flag>.<sanitised-value>`.
    pub fn may_set_flag_value(&self, region: &Region, flag: &str, value: Option<&str>) -> bool {
        let sanitised = sanitise_flag_value(value);
        self.pattern(
            &format!("flag.flags.{}.{}", flag.to_ascii_lowercase(), sanitised),
            region,
        )
    }

    /// `worldguard.region.addmember`.
    pub fn may_add_members(&self, region: &Region) -> bool {
        self.pattern("addmember", region)
    }

    /// `worldguard.region.addowner`.
    pub fn may_add_owners(&self, region: &Region) -> bool {
        self.pattern("addowner", region)
    }

    /// `worldguard.region.removemember`.
    pub fn may_remove_members(&self, region: &Region) -> bool {
        self.pattern("removemember", region)
    }

    /// `worldguard.region.removeowner`.
    pub fn may_remove_owners(&self, region: &Region) -> bool {
        self.pattern("removeowner", region)
    }

    fn plugin(&self, node: &str) -> bool {
        self.subject.has_permission(&format!("worldguard.{node}"))
    }

    fn pattern(&self, action: &str, region: &Region) -> bool {
        if !self.subject.is_player() {
            return true;
        }
        let id = region.id.as_str();
        match association(region, &member_of(self.subject)) {
            Association::Owner => {
                self.plugin(&format!("region.{action}.own.{id}"))
                    || self.plugin(&format!("region.{action}.member.{id}"))
            }
            Association::Member => self.plugin(&format!("region.{action}.member.{id}")),
            Association::NonMember => self.plugin(&format!("region.{action}.{id}")),
        }
    }
}

/// Upstream's flag-value node segment: lowercase, `[a-z0-9]` only, 20 chars,
/// and `unset` for a removed value.
pub fn sanitise_flag_value(value: Option<&str>) -> String {
    let Some(value) = value else {
        return String::from("unset");
    };
    let mut sanitised: String = value
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect();
    sanitised.truncate(20);
    sanitised
}

/// The id patterns for one action and region, as the model builds them. Useful
/// for documentation and for asserting the pattern in tests.
pub fn pattern_nodes(action: &str, region: &RegionId) -> Vec<String> {
    let id = region.as_str();
    vec![
        format!("worldguard.region.{action}.own.{id}"),
        format!("worldguard.region.{action}.member.{id}"),
        format!("worldguard.region.{action}.{id}"),
    ]
}
