//! Normative ordering.
//!
//! Owner: lane **W1-C**.
//!
//! Upstream's `NormativeOrders` builds the parent forest, walks it so children
//! land before their parents, then applies a *stable* sort by descending
//! priority. The order is what every flag query folds through, so it has to be
//! deterministic where upstream leaves `HashSet` iteration order unspecified.
//! We use the region id as the deterministic sibling tiebreak.
//!
//! Priority is dominant: a higher-priority parent does precede its child, which
//! is what upstream's stable sort does and what `FlagValueCalculatorTest`
//! pins. The child-before-parent rule applies only at equal priority, so an
//! equal-priority child still overrides an inherited value.

use std::collections::{BTreeMap, BTreeSet};

use crate::ids::RegionId;
use crate::region::Region;

/// The normative order of a set of regions.
pub fn ordered(regions: impl IntoIterator<Item = Region>) -> Vec<Region> {
    let mut regions: Vec<Region> = regions.into_iter().collect();
    sort(&mut regions);
    regions
}

/// Sort regions in place into normative order.
pub fn sort(regions: &mut Vec<Region>) {
    let mut seen: BTreeSet<RegionId> = BTreeSet::new();
    regions.retain(|region| seen.insert(region.id.clone()));

    let by_id: BTreeMap<RegionId, Region> = regions
        .iter()
        .cloned()
        .map(|region| (region.id.clone(), region))
        .collect();

    let mut children: BTreeMap<RegionId, Vec<RegionId>> = BTreeMap::new();
    for region in by_id.values() {
        if let Some(parent) = &region.parent
            && by_id.contains_key(parent)
        {
            children
                .entry(parent.clone())
                .or_default()
                .push(region.id.clone());
        }
    }

    let mut post_order: Vec<Region> = Vec::with_capacity(by_id.len());
    let mut done: BTreeSet<RegionId> = BTreeSet::new();
    let mut visiting: BTreeSet<RegionId> = BTreeSet::new();
    for id in by_id.keys() {
        emit(
            id,
            &by_id,
            &children,
            &mut done,
            &mut visiting,
            &mut post_order,
        );
    }
    for id in by_id.keys() {
        if !done.contains(id) {
            post_order.push(by_id[id].clone());
        }
    }

    post_order.sort_by_key(|region| std::cmp::Reverse(region.effective_priority()));

    let mut sorted: Vec<Region> = Vec::with_capacity(post_order.len());
    for region in post_order {
        let position = sorted.iter().position(|placed| {
            placed.effective_priority() == region.effective_priority()
                && is_ancestor(&by_id, &region.id, &placed.id)
        });
        match position {
            Some(index) => sorted.insert(index, region),
            None => sorted.push(region),
        }
    }

    *regions = sorted;
}

fn emit(
    id: &RegionId,
    by_id: &BTreeMap<RegionId, Region>,
    children: &BTreeMap<RegionId, Vec<RegionId>>,
    done: &mut BTreeSet<RegionId>,
    visiting: &mut BTreeSet<RegionId>,
    out: &mut Vec<Region>,
) {
    if done.contains(id) || !visiting.insert(id.clone()) {
        return;
    }
    if let Some(descendants) = children.get(id) {
        for child in descendants {
            emit(child, by_id, children, done, visiting, out);
        }
    }
    visiting.remove(id);
    done.insert(id.clone());
    if let Some(region) = by_id.get(id) {
        out.push(region.clone());
    }
}

/// Whether `id` sits below `candidate` in the parent chain of `by_id`.
fn is_ancestor(by_id: &BTreeMap<RegionId, Region>, id: &RegionId, candidate: &RegionId) -> bool {
    let mut current = Some(id.clone());
    let mut steps = 0;
    while let Some(region_id) = current {
        if &region_id == candidate {
            return true;
        }
        steps += 1;
        if steps > by_id.len() {
            return false;
        }
        current = by_id
            .get(&region_id)
            .and_then(|region| region.parent.clone());
    }
    false
}
