//! The spatial index.
//!
//! Owner: lane **W1-D**. A bounding-volume hierarchy over physical regions,
//! rebuilt lazily after any mutation. `touching` and `intersecting` return the
//! same sets as a scan of every region, in descending priority order with a
//! deterministic id tiebreak; the resolver applies child-before-parent on top.

use std::collections::BTreeMap;
use std::sync::{PoisonError, RwLock};

use crate::error::{Error, Result};
use crate::geom::{Aabb, BlockPos};
use crate::ids::RegionId;
use crate::index::{RegionIndex, RemovalStrategy};
use crate::region::{Region, Shape};

/// Regions bucketed into a binary bounding-volume tree.
pub struct SpatialIndex {
    regions: BTreeMap<RegionId, Region>,
    tree: RwLock<Option<TreeNode>>,
}

impl SpatialIndex {
    /// An empty index.
    pub fn new() -> Self {
        Self {
            regions: BTreeMap::new(),
            tree: RwLock::new(None),
        }
    }

    fn invalidate(&mut self) {
        *self
            .tree
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner) = None;
    }

    fn sorted_ids(&self, ids: &mut [RegionId]) {
        ids.sort_by(|a, b| {
            let a_region = &self.regions[a];
            let b_region = &self.regions[b];
            b_region
                .effective_priority()
                .cmp(&a_region.effective_priority())
                .then_with(|| a.cmp(b))
        });
    }

    fn touch_ids(&self, pos: BlockPos) -> Vec<RegionId> {
        let mut ids = Vec::new();
        self.with_tree(|tree| {
            if let Some(tree) = tree {
                tree.collect_touching(pos, &mut ids);
            }
        });
        self.sorted_ids(&mut ids);
        ids
    }

    fn intersect_ids(&self, bounds: Aabb) -> Vec<RegionId> {
        let mut ids = Vec::new();
        self.with_tree(|tree| {
            if let Some(tree) = tree {
                tree.collect_intersecting(bounds, &mut ids);
            }
        });
        ids.retain(|id| self.regions[id].is_physical());
        self.sorted_ids(&mut ids);
        ids
    }

    fn with_tree<R>(&self, visit: impl FnOnce(Option<&TreeNode>) -> R) -> R {
        {
            let tree = self.tree.read().unwrap_or_else(PoisonError::into_inner);
            if tree.is_some() {
                return visit(tree.as_ref());
            }
        }

        let mut tree = self.tree.write().unwrap_or_else(PoisonError::into_inner);
        if tree.is_none() {
            let items: Vec<(RegionId, Aabb)> = self
                .regions
                .values()
                .filter(|region| region.is_physical())
                .filter_map(|region| region.bounds().map(|bounds| (region.id.clone(), bounds)))
                .collect();
            *tree = build_tree(items);
        }
        visit(tree.as_ref())
    }
}

impl Default for SpatialIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl RegionIndex for SpatialIndex {
    fn get(&self, id: &str) -> Option<&Region> {
        RegionId::new(id)
            .ok()
            .and_then(|id| self.regions.get(id.as_str()))
    }

    fn insert(&mut self, region: Region) -> Result<()> {
        self.regions.insert(region.id.clone(), region);
        self.invalidate();
        Ok(())
    }

    fn remove(&mut self, id: &str, strategy: RemovalStrategy) -> Result<Vec<Region>> {
        let id = RegionId::new(id)?;
        if !self.regions.contains_key(&id) {
            return Err(Error::UnknownRegion(id));
        }

        let mut removed = Vec::new();
        match strategy {
            RemovalStrategy::RemoveChildren => remove_subtree(&mut self.regions, &id, &mut removed),
            RemovalStrategy::UnremoveChildren => {
                let children: Vec<RegionId> = self
                    .regions
                    .values()
                    .filter(|region| region.parent.as_ref() == Some(&id))
                    .map(|region| region.id.clone())
                    .collect();
                for child in children {
                    if let Some(region) = self.regions.get_mut(&child) {
                        region.parent = None;
                    }
                }
                if let Some(region) = self.regions.remove(&id) {
                    removed.push(region);
                }
            }
        }

        removed.sort_by(|a, b| a.id.cmp(&b.id));
        self.invalidate();
        Ok(removed)
    }

    fn touching(&self, pos: BlockPos, visit: &mut dyn FnMut(&Region)) {
        for id in self.touch_ids(pos) {
            if let Some(region) = self.regions.get(&id)
                && region.contains(pos)
            {
                visit(region);
            }
        }
    }

    fn intersecting(&self, shape: &Shape, visit: &mut dyn FnMut(&Region)) {
        let Some(bounds) = shape.bounds() else {
            return;
        };
        for id in self.intersect_ids(bounds) {
            if let Some(region) = self.regions.get(&id)
                && region.shape.intersects(shape)
            {
                visit(region);
            }
        }
    }

    fn len(&self) -> usize {
        self.regions.len()
    }

    fn regions(&self) -> Vec<&Region> {
        let mut ids: Vec<RegionId> = self.regions.keys().cloned().collect();
        self.sorted_ids(&mut ids);
        ids.iter().filter_map(|id| self.regions.get(id)).collect()
    }
}

fn remove_subtree(
    regions: &mut BTreeMap<RegionId, Region>,
    id: &RegionId,
    removed: &mut Vec<Region>,
) {
    let children: Vec<RegionId> = regions
        .values()
        .filter(|region| region.parent.as_ref() == Some(id))
        .map(|region| region.id.clone())
        .collect();
    if let Some(region) = regions.remove(id) {
        removed.push(region);
    }
    for child in children {
        remove_subtree(regions, &child, removed);
    }
}

struct TreeNode {
    bounds: Aabb,
    node: NodeKind,
}

enum NodeKind {
    Leaf(Vec<RegionId>),
    Branch(Box<TreeNode>, Box<TreeNode>),
}

const LEAF_SIZE: usize = 4;

fn build_tree(mut items: Vec<(RegionId, Aabb)>) -> Option<TreeNode> {
    if items.is_empty() {
        return None;
    }
    let bounds = union_bounds(&items);
    if items.len() <= LEAF_SIZE {
        return Some(TreeNode {
            bounds,
            node: NodeKind::Leaf(items.into_iter().map(|(id, _)| id).collect()),
        });
    }

    let extent = (
        bounds.max.x as i64 - bounds.min.x as i64,
        bounds.max.y as i64 - bounds.min.y as i64,
        bounds.max.z as i64 - bounds.min.z as i64,
    );
    let axis = if extent.0 >= extent.1 && extent.0 >= extent.2 {
        0
    } else if extent.1 >= extent.2 {
        1
    } else {
        2
    };
    items.sort_by(|(a_id, a), (b_id, b)| {
        center_along(a, axis)
            .cmp(&center_along(b, axis))
            .then_with(|| a_id.cmp(b_id))
    });

    let right = items.split_off(items.len() / 2);
    let left = build_tree(items).expect("non-empty half");
    let right = build_tree(right).expect("non-empty half");
    Some(TreeNode {
        bounds,
        node: NodeKind::Branch(Box::new(left), Box::new(right)),
    })
}

fn center_along(bounds: &Aabb, axis: usize) -> i64 {
    let (min, max) = match axis {
        0 => (bounds.min.x, bounds.max.x),
        1 => (bounds.min.y, bounds.max.y),
        _ => (bounds.min.z, bounds.max.z),
    };
    min as i64 + max as i64
}

fn union_bounds(items: &[(RegionId, Aabb)]) -> Aabb {
    let mut min = items[0].1.min;
    let mut max = items[0].1.max;
    for (_, bounds) in items {
        min = min.min(bounds.min);
        max = max.max(bounds.max);
    }
    Aabb { min, max }
}

impl TreeNode {
    fn collect_touching(&self, pos: BlockPos, out: &mut Vec<RegionId>) {
        if !self.bounds.contains(pos) {
            return;
        }
        match &self.node {
            NodeKind::Leaf(ids) => out.extend(ids.iter().cloned()),
            NodeKind::Branch(left, right) => {
                left.collect_touching(pos, out);
                right.collect_touching(pos, out);
            }
        }
    }

    fn collect_intersecting(&self, bounds: Aabb, out: &mut Vec<RegionId>) {
        if !self.bounds.intersects(&bounds) {
            return;
        }
        match &self.node {
            NodeKind::Leaf(ids) => out.extend(ids.iter().cloned()),
            NodeKind::Branch(left, right) => {
                left.collect_intersecting(bounds, out);
                right.collect_intersecting(bounds, out);
            }
        }
    }
}
