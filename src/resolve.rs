//! Flag resolution.
//!
//! Owner: lane **W2-A**. This is the port of upstream
//! `FlagValueCalculator`: the minimum-priority cutoff, the ignored-ancestor set,
//! per-step region-group filtering, parent walking, membership-as-default,
//! implicit-with-membership for BUILD, the global-region PASSTHROUGH and
//! prevents-allow-on-global cases, and map-flag lookups.
//!
//! One deliberate difference from upstream, forced by Rust's type system:
//! upstream returns the first value of a `HashMap`, whose iteration order is
//! unspecified. [`Resolver::query_value`] therefore takes the first value in
//! normative order (descending priority, then region id ascending), which is
//! the value a reader of the sorted list expects. State flags are unaffected:
//! their conflict strategy folds every value and is order-independent.
//!
//! The behaviour oracle is upstream `FlagValueCalculatorTest` (93 scenarios),
//! transcribed in `tests/resolve.rs`.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::{Member, association};
use crate::error::{Error, Result};
use crate::flag::parse::{FlagSpec, FlagType, get};
use crate::flag::state::{Association, FlagValue, RegionGroup, State, combine, deny_to_none, test};
use crate::ids::RegionId;
use crate::query::{Membership, Subject};
use crate::region::Region;

/// Where a region's ancestors can be found.
///
/// A [`Region`] stores its parent by id, while upstream keeps an object
/// reference; the resolver needs the same reachability, so the caller supplies
/// it. The manager's index and a test fixture's map both implement this.
pub trait RegionSource {
    /// A region by id, if the source knows it.
    fn region(&self, id: &RegionId) -> Option<&Region>;
}

impl RegionSource for BTreeMap<RegionId, Region> {
    fn region(&self, id: &RegionId) -> Option<&Region> {
        self.get(id)
    }
}

/// A player subject: the upstream `LocalPlayer.getAssociation` rule.
///
/// The association over a list of regions is `OWNER` if the player owns any of
/// them, `MEMBER` if the player is a member of any, and `NON_MEMBER`
/// otherwise. The list is the walk from the queried region up its parent chain,
/// so a membership-only flag on a parent applies when the player belongs to the
/// child.
#[derive(Clone, Copy, Debug)]
pub struct PlayerSubject<'a>(pub &'a Member);

impl Subject for PlayerSubject<'_> {
    fn association(&self, seen: &[&Region]) -> Association {
        let mut member = false;
        for region in seen {
            match association(region, self.0) {
                Association::Owner => return Association::Owner,
                Association::Member => member = true,
                Association::NonMember => {}
            }
        }
        if member {
            Association::Member
        } else {
            Association::NonMember
        }
    }
}

/// The effective flag resolution over one applicable region set.
///
/// `applicable` must already be in normative order; `global` is appended last,
/// exactly as upstream concatenates it. Ancestors that are not in `applicable`
/// are reached through `source`.
pub struct Resolver<'a> {
    applicable: Vec<&'a Region>,
    global: Option<&'a Region>,
    source: &'a dyn RegionSource,
}

impl<'a> Resolver<'a> {
    /// Build a resolver over an already-sorted list plus an optional global
    /// region.
    pub fn new(
        applicable: Vec<&'a Region>,
        global: Option<&'a Region>,
        source: &'a dyn RegionSource,
    ) -> Self {
        Self {
            applicable,
            global,
            source,
        }
    }

    /// The regions in the order resolution visits them: the applicable list,
    /// then the global region.
    pub fn iter(&self) -> impl Iterator<Item = &'a Region> {
        self.applicable.iter().copied().chain(self.global)
    }

    /// The applicable regions, without the global region.
    pub fn applicable(&self) -> &[&'a Region] {
        &self.applicable
    }

    /// The global region, if one is in play.
    pub fn global(&self) -> Option<&'a Region> {
        self.global
    }

    /// Upstream `FlagValueCalculator.getPriorityOf`: the global region is
    /// always the minimum priority, whatever it stores.
    pub fn priority(region: &Region) -> i32 {
        region.effective_priority()
    }

    /// The membership of `subject` over every counted region.
    ///
    /// A region counts when its PASSTHROUGH is not `ALLOW` and no counted
    /// region with a higher priority exists. The first counted region sets the
    /// cutoff, so lower-priority regions are ignored outright.
    pub fn membership(&self, subject: &dyn Subject) -> Membership {
        let mut minimum_priority = i32::MIN;
        let mut result = Membership::NoRegions;
        let mut ignored: BTreeSet<RegionId> = BTreeSet::new();

        for region in self.iter() {
            let priority = Self::priority(region);
            if priority < minimum_priority {
                break;
            }
            if self.effective_state(region, "passthrough", Some(subject)) == Some(State::Allow) {
                continue;
            }
            if ignored.contains(&region.id) {
                continue;
            }
            minimum_priority = priority;
            if RegionGroup::Members.contains(subject.association(&self.chain(region))) {
                result = Membership::Success;
                self.add_parents(&mut ignored, region);
            } else {
                return Membership::Fail;
            }
        }

        result
    }

    /// Every effective value of `flag`, in normative order.
    ///
    /// `BUILD` requires a subject; without one this is an error rather than a
    /// panic, which is the one place we tighten an upstream `NullPointerException`.
    pub fn query_all(&self, subject: Option<&dyn Subject>, flag: &str) -> Result<Vec<FlagValue>> {
        let spec = get(flag).ok_or_else(|| Error::UnknownFlag(flag.to_owned()))?;
        self.query_all_spec(subject, spec, false)
    }

    /// [`Self::query_all`] against a spec that is already resolved.
    pub fn query_all_spec(
        &self,
        subject: Option<&dyn Subject>,
        spec: &FlagSpec,
        accept_one: bool,
    ) -> Result<Vec<FlagValue>> {
        if requires_subject(spec) && subject.is_none() {
            return Err(Error::Usage(format!(
                "The '{}' flag requires a subject",
                spec.name
            )));
        }

        // Flags with a conflict strategy must see every value, so they cannot
        // take the first-value shortcut.
        let accept_one = accept_one && !has_conflict_strategy(spec);
        let mut minimum_priority = i32::MIN;
        let mut considered: Vec<FlagValue> = Vec::new();
        let mut ignored: BTreeSet<RegionId> = BTreeSet::new();

        for region in self.iter() {
            let priority = Self::priority(region);
            if priority < minimum_priority {
                break;
            }
            if ignored.contains(&region.id) {
                continue;
            }

            if let Some(value) = self.effective_flag(region, spec.name, subject) {
                minimum_priority = priority;
                if accept_one {
                    return Ok(vec![value]);
                }
                considered.push(value);
            }

            self.add_parents(&mut ignored, region);

            // BUILD is implicitly set on every region whose PASSTHROUGH is not
            // ALLOW, which is what makes an unflagged region deny building to a
            // non-member.
            if priority != minimum_priority
                && implicitly_set_with_membership(spec)
                && self.effective_state(region, "passthrough", subject) != Some(State::Allow)
            {
                minimum_priority = priority;
            }
        }

        if considered.is_empty() && uses_membership_as_default(spec) {
            let subject = subject.expect("a membership-default flag requires a subject");
            match self.membership(subject) {
                Membership::Fail => return Ok(Vec::new()),
                Membership::Success => return Ok(vec![FlagValue::State(State::Allow)]),
                Membership::NoRegions => {}
            }
        }

        if considered.is_empty() {
            return Ok(default_value(spec).into_iter().collect());
        }

        Ok(considered)
    }

    /// The winning value of `flag`: the conflict-strategy fold for state flags,
    /// the first value in normative order for everything else.
    pub fn query_value(
        &self,
        subject: Option<&dyn Subject>,
        flag: &str,
    ) -> Result<Option<FlagValue>> {
        let spec = get(flag).ok_or_else(|| Error::UnknownFlag(flag.to_owned()))?;
        let values = self.query_all_spec(subject, spec, true)?;
        Ok(choose_value(spec, &values))
    }

    /// The folded state of one or more state flags, stopping at the first
    /// `DENY`.
    pub fn query_state(
        &self,
        subject: Option<&dyn Subject>,
        flags: &[&str],
    ) -> Result<Option<State>> {
        let mut value = None;
        for flag in flags {
            let next = self.query_value(subject, flag)?.as_ref().and_then(as_state);
            value = combine(&[value, next]);
            if value == Some(State::Deny) {
                break;
            }
        }
        Ok(value)
    }

    /// The winning value of a keyed map flag, with an optional fallback flag.
    ///
    /// Upstream's `MapFlag` is an add-on extension point and registers no
    /// instance in 7.0.22, so no stored flag can hold a keyed map. The keyed
    /// half therefore yields nothing and the fallback half runs exactly as
    /// upstream: the same minimum-priority cutoff, the fallback's own conflict
    /// strategy, then the map default and finally the fallback default.
    pub fn query_map_value(
        &self,
        subject: Option<&dyn Subject>,
        flag: &str,
        key: &str,
        fallback: Option<&str>,
    ) -> Result<Option<FlagValue>> {
        let fallback_spec = match fallback {
            Some(name) => Some(get(name).ok_or_else(|| Error::UnknownFlag(name.to_owned()))?),
            None => None,
        };

        let mut minimum_priority = i32::MIN;
        let mut considered: Vec<FlagValue> = Vec::new();
        let mut fallback_values: Vec<FlagValue> = Vec::new();
        let mut ignored: BTreeSet<RegionId> = BTreeSet::new();

        for region in self.iter() {
            let priority = Self::priority(region);
            if priority < minimum_priority {
                break;
            }
            if ignored.contains(&region.id) {
                continue;
            }

            match self.effective_map_value(region, flag, key, subject) {
                Some(value) => {
                    minimum_priority = priority;
                    considered.push(value);
                }
                None => {
                    if let Some(spec) = fallback_spec
                        && let Some(value) = self.effective_flag(region, spec.name, subject)
                    {
                        minimum_priority = priority;
                        fallback_values.push(value);
                    }
                }
            }

            self.add_parents(&mut ignored, region);
        }

        if considered.is_empty() {
            if let Some(spec) = fallback_spec {
                if !fallback_values.is_empty() {
                    return Ok(choose_value(spec, &fallback_values));
                }
                return Ok(default_value(spec));
            }
            return Ok(None);
        }

        Ok(considered.into_iter().next())
    }

    /// A region's own effective value for a flag, walking parents on miss.
    ///
    /// This is upstream `getEffectiveFlagOf`, including both global-region
    /// special cases.
    pub fn effective_flag(
        &self,
        region: &Region,
        name: &str,
        subject: Option<&dyn Subject>,
    ) -> Option<FlagValue> {
        let spec = get(name)?;

        if region.id.is_global() {
            if spec.name == "passthrough" {
                let passthrough = region.flag("passthrough").and_then(as_state);
                return if passthrough == Some(State::Deny)
                    || (passthrough != Some(State::Allow) && has_members_or_owners(region))
                {
                    // The global region behaves like a regular region without
                    // PASSTHROUGH, so there is nothing to inherit.
                    None
                } else {
                    Some(FlagValue::State(State::Allow))
                };
            }

            if prevents_allow_on_global(spec) {
                return match region.flag(name).and_then(as_state) {
                    Some(State::Allow) => None,
                    other => other.map(FlagValue::State),
                };
            }
        }

        let mut seen: Vec<&Region> = Vec::new();
        let mut visited: BTreeSet<RegionId> = BTreeSet::new();
        let mut current = Some(region);

        while let Some(region) = current {
            if !visited.insert(region.id.clone()) {
                // A cycle can only arrive from hand-edited storage; stop rather
                // than loop forever.
                return None;
            }
            seen.extend(self.chain(region));

            if let Some(value) = region.flag(name)
                && self.group_applies(region, spec, subject, &seen)
            {
                return Some(value.clone());
            }

            current = region
                .parent
                .as_ref()
                .and_then(|parent| self.source.region(parent));
        }

        None
    }

    /// The chain from a region up to its root.
    ///
    /// Upstream's `ProtectedRegion.isMember`/`isOwner` also accept membership in
    /// any ancestor, so a subject must be asked about every region it walked
    /// plus that region's ancestors. Expanding each step of the walk to its
    /// chain reproduces `getAssociation(seen)` exactly, and a single region's
    /// chain is `getMembership`'s `singletonList` + parent-aware membership.
    fn chain<'b>(&'b self, region: &'b Region) -> Vec<&'b Region> {
        let mut chain: Vec<&Region> = Vec::new();
        let mut visited: BTreeSet<RegionId> = BTreeSet::new();
        let mut current = Some(region);
        while let Some(region) = current {
            if !visited.insert(region.id.clone()) {
                break;
            }
            chain.push(region);
            current = region
                .parent
                .as_ref()
                .and_then(|parent| self.source.region(parent));
        }
        chain
    }

    /// The group-flag decision for one step of the parent walk.
    fn group_applies(
        &self,
        region: &Region,
        spec: &FlagSpec,
        subject: Option<&dyn Subject>,
        seen: &[&Region],
    ) -> bool {
        let group = region.group(spec.name).unwrap_or(spec.group_default);
        match subject {
            None => group.contains(Association::NonMember),
            Some(subject) => group.contains(subject.association(seen)),
        }
    }

    /// The keyed value of a map flag on a region, walking parents.
    fn effective_map_value(
        &self,
        region: &Region,
        _flag: &str,
        _key: &str,
        _subject: Option<&dyn Subject>,
    ) -> Option<FlagValue> {
        // No registered flag stores a keyed map; see `query_map_value`.
        let _ = region;
        None
    }

    fn effective_state(
        &self,
        region: &Region,
        name: &str,
        subject: Option<&dyn Subject>,
    ) -> Option<State> {
        self.effective_flag(region, name, subject)
            .and_then(|value| as_state(&value))
    }

    /// Add every ancestor of `region` to the ignored set.
    fn add_parents(&self, ignored: &mut BTreeSet<RegionId>, region: &Region) {
        let mut visited: BTreeSet<RegionId> = BTreeSet::new();
        let mut current = region
            .parent
            .as_ref()
            .and_then(|parent| self.source.region(parent));
        while let Some(parent) = current {
            if !visited.insert(parent.id.clone()) {
                break;
            }
            ignored.insert(parent.id.clone());
            current = parent
                .parent
                .as_ref()
                .and_then(|next| self.source.region(next));
        }
    }
}

/// Whether a region carries any owner or member.
pub fn has_members_or_owners(region: &Region) -> bool {
    !region.owners.is_empty() || !region.members.is_empty()
}

/// The value a flag answers when no region sets it.
///
/// Upstream's `StateFlag.getDefault` is `def ? ALLOW : null`, so a state flag
/// whose stored registry default is `DENY` has no default at all. Other flag
/// classes return their registry default as-is.
pub fn default_value(spec: &FlagSpec) -> Option<FlagValue> {
    match (&spec.default, spec.kind) {
        (Some(FlagValue::State(State::Deny)), FlagType::StateFlag | FlagType::BuildFlag) => None,
        (Some(value), _) => Some(value.clone()),
        (None, _) => None,
    }
}

/// Pick the winning value out of a value list, per the flag's conflict strategy.
pub fn choose_value(spec: &FlagSpec, values: &[FlagValue]) -> Option<FlagValue> {
    if has_conflict_strategy(spec) {
        let mut state = None;
        for value in values {
            if let Some(next) = as_state(value) {
                state = combine(&[state, Some(next)]);
                if state == Some(State::Deny) {
                    break;
                }
            }
        }
        state.map(FlagValue::State)
    } else {
        values.first().cloned()
    }
}

/// Upstream `StateFlag.test`: at least one `ALLOW` and no `DENY`.
pub fn test_states(states: &[Option<State>]) -> bool {
    test(states.iter())
}

/// The `testBuild` fold: `combine(deny_to_none(BUILD), extra flags)`.
pub fn build_allows(build: Option<State>, extra: Option<State>) -> bool {
    test([deny_to_none(build), extra].iter())
}

/// Whether a flag folds all of its values into a "best" one.
///
/// Upstream `Flag.hasConflictStrategy` is overridden only by `StateFlag`
/// (and `BuildFlag`, which extends it).
pub fn has_conflict_strategy(spec: &FlagSpec) -> bool {
    matches!(spec.kind, FlagType::StateFlag | FlagType::BuildFlag)
}

/// Whether the flag is BUILD, which needs a subject and derives its answer from
/// membership.
fn is_build(spec: &FlagSpec) -> bool {
    matches!(spec.kind, FlagType::BuildFlag)
}

fn requires_subject(spec: &FlagSpec) -> bool {
    is_build(spec)
}

fn implicitly_set_with_membership(spec: &FlagSpec) -> bool {
    is_build(spec)
}

fn uses_membership_as_default(spec: &FlagSpec) -> bool {
    is_build(spec)
}

fn prevents_allow_on_global(spec: &FlagSpec) -> bool {
    is_build(spec)
}

/// A flag value as a state, if it is one.
pub fn as_state(value: &FlagValue) -> Option<State> {
    match value {
        FlagValue::State(state) => Some(*state),
        _ => None,
    }
}
