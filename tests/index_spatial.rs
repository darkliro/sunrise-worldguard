use sunrise_worldguard::geom::{BlockPos, IVec2};
use sunrise_worldguard::ids::RegionId;
use sunrise_worldguard::index::spatial::SpatialIndex;
use sunrise_worldguard::index::{RegionIndex, RemovalStrategy};
use sunrise_worldguard::region::{Region, Shape};

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn cuboid(id: &str, priority: i32, min: BlockPos, max: BlockPos) -> Region {
    let mut region = Region::new(RegionId::new(id).unwrap(), Shape::cuboid(min, max));
    region.priority = priority;
    region
}

fn ids(regions: Vec<&Region>) -> Vec<String> {
    let mut ids: Vec<String> = regions
        .into_iter()
        .map(|region| region.id.to_string())
        .collect();
    ids.sort();
    ids
}

fn brute_touching(index: &SpatialIndex, pos: BlockPos) -> Vec<String> {
    ids(index
        .regions()
        .into_iter()
        .filter(|region| region.contains(pos))
        .collect())
}

fn brute_intersecting(index: &SpatialIndex, shape: &Shape) -> Vec<String> {
    ids(index
        .regions()
        .into_iter()
        .filter(|region| region.is_physical() && region.shape.intersects(shape))
        .collect())
}

fn indexed_touching(index: &SpatialIndex, pos: BlockPos) -> Vec<String> {
    let mut found = Vec::new();
    index.touching(pos, &mut |region| found.push(region.id.to_string()));
    found.sort();
    found
}

fn indexed_intersecting(index: &SpatialIndex, shape: &Shape) -> Vec<String> {
    let mut found = Vec::new();
    index.intersecting(shape, &mut |region| found.push(region.id.to_string()));
    found.sort();
    found
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) as u32
    }

    fn range(&mut self, low: i32, high: i32) -> i32 {
        low + (self.next() % (high - low + 1) as u32) as i32
    }
}

#[test]
fn random_sets_match_a_brute_force_scan() {
    let mut rng = Rng(0x5EED_1234);
    let mut index = SpatialIndex::new();

    for i in 0..120 {
        let min = p(rng.range(-20, 20), rng.range(-5, 10), rng.range(-20, 20));
        let max = p(
            min.x + rng.range(0, 8),
            min.y + rng.range(0, 6),
            min.z + rng.range(0, 8),
        );
        let priority = rng.range(-3, 3);
        let id = format!("r{i}");
        if i % 5 == 0 {
            let points = vec![
                IVec2::new(min.x, min.z),
                IVec2::new(max.x, min.z),
                IVec2::new(max.x, max.z),
                IVec2::new(min.x, max.z),
            ];
            let shape = Shape::polygon(points, min.y, max.y).unwrap();
            let mut region = Region::new(RegionId::new(id).unwrap(), shape);
            region.priority = priority;
            index.insert(region).unwrap();
        } else {
            index.insert(cuboid(&id, priority, min, max)).unwrap();
        }
    }

    for _ in 0..100 {
        let pos = p(rng.range(-25, 25), rng.range(-8, 15), rng.range(-25, 25));
        assert_eq!(
            indexed_touching(&index, pos),
            brute_touching(&index, pos),
            "touching {pos:?}"
        );
    }

    for _ in 0..100 {
        let min = p(rng.range(-25, 20), rng.range(-8, 10), rng.range(-25, 20));
        let max = p(
            min.x + rng.range(0, 10),
            min.y + rng.range(0, 8),
            min.z + rng.range(0, 10),
        );
        let shape = if rng.next().is_multiple_of(2) {
            Shape::cuboid(min, max)
        } else {
            Shape::polygon(
                vec![
                    IVec2::new(min.x, min.z),
                    IVec2::new(max.x + 1, min.z),
                    IVec2::new(max.x + 1, max.z + 1),
                    IVec2::new(min.x, max.z + 1),
                ],
                min.y,
                max.y,
            )
            .unwrap()
        };
        assert_eq!(
            indexed_intersecting(&index, &shape),
            brute_intersecting(&index, &shape),
            "intersecting {shape:?}"
        );
    }
}

#[test]
fn results_are_ordered_by_priority_then_id() {
    let mut index = SpatialIndex::new();
    index
        .insert(cuboid("low", 1, p(0, 0, 0), p(10, 10, 10)))
        .unwrap();
    index
        .insert(cuboid("high", 5, p(0, 0, 0), p(10, 10, 10)))
        .unwrap();
    index
        .insert(cuboid("tie-b", 5, p(0, 0, 0), p(10, 10, 10)))
        .unwrap();
    index
        .insert(cuboid("tie-a", 5, p(0, 0, 0), p(10, 10, 10)))
        .unwrap();

    let mut found = Vec::new();
    index.touching(p(1, 1, 1), &mut |region| found.push(region.id.to_string()));
    assert_eq!(found, ["high", "tie-a", "tie-b", "low"]);
}

#[test]
fn remove_children_deletes_the_whole_subtree() {
    let mut index = SpatialIndex::new();
    index
        .insert(cuboid("root", 0, p(0, 0, 0), p(1, 1, 1)))
        .unwrap();
    for child in ["a", "b"] {
        let mut region = cuboid(child, 0, p(0, 0, 0), p(1, 1, 1));
        region.parent = Some(RegionId::new("root").unwrap());
        index.insert(region).unwrap();
    }
    let mut grandchild = cuboid("aa", 0, p(0, 0, 0), p(1, 1, 1));
    grandchild.parent = Some(RegionId::new("a").unwrap());
    index.insert(grandchild).unwrap();
    index
        .insert(cuboid("other", 0, p(0, 0, 0), p(1, 1, 1)))
        .unwrap();

    let removed = index
        .remove("root", RemovalStrategy::RemoveChildren)
        .unwrap();
    assert_eq!(
        removed
            .iter()
            .map(|region| region.id.as_str())
            .collect::<Vec<_>>(),
        ["a", "aa", "b", "root"]
    );
    assert_eq!(index.len(), 1);
    assert!(index.get("other").is_some());
    assert!(index.get("root").is_none());
}

#[test]
fn unremove_children_keeps_the_subtree_and_clears_parents() {
    let mut index = SpatialIndex::new();
    index
        .insert(cuboid("root", 0, p(0, 0, 0), p(1, 1, 1)))
        .unwrap();
    for child in ["a", "b"] {
        let mut region = cuboid(child, 0, p(0, 0, 0), p(1, 1, 1));
        region.parent = Some(RegionId::new("root").unwrap());
        index.insert(region).unwrap();
    }

    let removed = index
        .remove("root", RemovalStrategy::UnremoveChildren)
        .unwrap();
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].id.as_str(), "root");
    assert_eq!(index.len(), 2);
    for child in ["a", "b"] {
        let region = index.get(child).unwrap();
        assert_eq!(region.parent, None, "{child} parent cleared");
    }
}

#[test]
fn insert_replaces_and_get_normalises() {
    let mut index = SpatialIndex::new();
    index
        .insert(cuboid("Spawn", 0, p(0, 0, 0), p(1, 1, 1)))
        .unwrap();
    assert!(index.get("SPAWN").is_some());

    index
        .insert(cuboid("spawn", 0, p(5, 5, 5), p(9, 9, 9)))
        .unwrap();
    assert_eq!(index.len(), 1);
    let region = index.get("spawn").unwrap();
    assert_eq!(region.bounds().unwrap().min, p(5, 5, 5));
}

#[test]
fn global_regions_are_never_returned() {
    let mut index = SpatialIndex::new();
    index.insert(Region::global()).unwrap();
    index
        .insert(cuboid("a", 0, p(0, 0, 0), p(2, 2, 2)))
        .unwrap();

    assert!(indexed_touching(&index, p(0, 0, 0)).contains(&"a".to_owned()));
    assert!(!indexed_touching(&index, p(0, 0, 0)).contains(&"__global__".to_owned()));
    assert!(
        indexed_intersecting(&index, &Shape::cuboid(p(0, 0, 0), p(2, 2, 2)))
            .contains(&"a".to_owned())
    );
    assert!(
        !indexed_intersecting(&index, &Shape::global())
            .iter()
            .any(|id| id == "__global__")
    );
}

#[test]
fn empty_and_unknown_regions_behave() {
    let index = SpatialIndex::new();
    assert!(index.is_empty());
    assert_eq!(index.len(), 0);
    assert!(index.get("missing").is_none());

    let mut index = SpatialIndex::new();
    assert!(
        index
            .remove("missing", RemovalStrategy::RemoveChildren)
            .is_err()
    );
}
