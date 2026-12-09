use sunrise_worldguard::geom::{BlockPos, IVec2};
use sunrise_worldguard::region::{Region, Shape};

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn square(min_x: i32, min_z: i32, size: i32) -> Shape {
    let points = vec![
        IVec2::new(min_x, min_z),
        IVec2::new(min_x + size, min_z),
        IVec2::new(min_x + size, min_z + size),
        IVec2::new(min_x, min_z + size),
    ];
    Shape::polygon(points, 0, 10).unwrap()
}

fn region(id: &str, shape: Shape) -> Region {
    Region::new(sunrise_worldguard::ids::RegionId::new(id).unwrap(), shape)
}

#[test]
fn cuboid_contains_is_inclusive_on_both_corners() {
    let shape = Shape::cuboid(p(0, 0, 0), p(2, 3, 4));
    for pos in [p(0, 0, 0), p(2, 3, 4), p(1, 2, 2)] {
        assert!(shape.contains(pos), "{pos:?} inside");
    }
    for pos in [p(-1, 0, 0), p(3, 0, 0), p(0, -1, 0), p(0, 4, 0), p(0, 0, 5)] {
        assert!(!shape.contains(pos), "{pos:?} outside");
    }
}

#[test]
fn cuboid_contains_handles_extreme_corners() {
    let shape = Shape::cuboid(
        p(i32::MIN, i32::MIN, i32::MIN),
        p(i32::MAX, i32::MAX, i32::MAX),
    );
    assert!(shape.contains(p(i32::MIN, 0, i32::MAX)));
}

#[test]
fn polygon_contains_vertices_edges_and_interior() {
    let shape = square(0, 0, 4);
    for pos in [
        p(0, 0, 0),
        p(4, 0, 0),
        p(4, 0, 4),
        p(0, 5, 4),
        p(2, 0, 0),
        p(2, 5, 2),
        p(4, 5, 2),
    ] {
        assert!(shape.contains(pos), "{pos:?} inside");
    }
    for pos in [
        p(5, 0, 2),
        p(-1, 0, 2),
        p(2, 0, 5),
        p(2, 0, -1),
        p(2, 11, 2),
    ] {
        assert!(!shape.contains(pos), "{pos:?} outside");
    }
}

#[test]
fn polygon_slab_guard_is_inclusive() {
    let shape = Shape::polygon(
        vec![
            IVec2::new(0, 0),
            IVec2::new(10, 0),
            IVec2::new(10, 10),
            IVec2::new(0, 10),
        ],
        10,
        20,
    )
    .unwrap();
    assert!(shape.contains(p(5, 10, 5)));
    assert!(shape.contains(p(5, 20, 5)));
    assert!(!shape.contains(p(5, 9, 5)));
    assert!(!shape.contains(p(5, 21, 5)));
}

#[test]
fn polygon_scanline_accepts_the_shared_edge_like_upstream() {
    let left = square(0, 0, 4);
    let right = square(4, 0, 4);
    assert!(left.contains(p(4, 0, 2)));
    assert!(right.contains(p(4, 0, 2)));
}

#[test]
fn self_touching_polygon_is_handled_without_panicking() {
    let shape = Shape::polygon(
        vec![
            IVec2::new(0, 0),
            IVec2::new(4, 0),
            IVec2::new(4, 4),
            IVec2::new(2, 2),
            IVec2::new(0, 4),
            IVec2::new(2, 2),
        ],
        0,
        10,
    )
    .unwrap();
    assert!(shape.contains(p(0, 0, 0)));
    assert!(
        shape.contains(p(2, 0, 2)),
        "the repeated vertex is contained"
    );
    assert!(!shape.contains(p(5, 0, 5)));
}

#[test]
fn global_contains_nothing() {
    let global = Shape::global();
    assert!(!global.contains(p(0, 0, 0)));
    assert!(!Region::global().contains(p(0, 0, 0)));
    assert!(!Region::global().intersects(&Region::global()));
}

#[test]
fn cuboid_overlap_matches_the_bounding_box() {
    let a = Shape::cuboid(p(0, 0, 0), p(2, 2, 2));
    let shared_block = Shape::cuboid(p(2, 2, 2), p(4, 4, 4));
    let adjacent = Shape::cuboid(p(3, 0, 0), p(5, 2, 2));
    let disjoint_y = Shape::cuboid(p(0, 3, 0), p(2, 5, 2));

    assert!(a.intersects(&shared_block));
    assert!(shared_block.intersects(&a));
    assert!(!a.intersects(&adjacent));
    assert!(!a.intersects(&disjoint_y));
}

#[test]
fn polygon_overlap_needs_positive_area() {
    let left = square(0, 0, 4);
    let right = square(4, 0, 4);
    let overlapping = square(2, 2, 4);

    assert!(!left.intersects(&right), "a shared edge is not an overlap");
    assert!(!right.intersects(&left));
    assert!(left.intersects(&overlapping));
    assert!(overlapping.intersects(&left));
}

#[test]
fn cuboid_and_polygon_overlap_uses_the_exact_outline() {
    let blocks = Shape::cuboid(p(0, 0, 0), p(1, 1, 1));
    let covering = square(0, 0, 4);
    let touching = Shape::polygon(
        vec![
            IVec2::new(2, 0),
            IVec2::new(4, 0),
            IVec2::new(4, 2),
            IVec2::new(2, 2),
        ],
        0,
        10,
    )
    .unwrap();
    let away = square(5, 5, 4);

    assert!(blocks.intersects(&covering));
    assert!(covering.intersects(&blocks));
    assert!(!blocks.intersects(&touching));
    assert!(!blocks.intersects(&away));

    let far_y = Shape::polygon(
        vec![
            IVec2::new(0, 0),
            IVec2::new(4, 0),
            IVec2::new(4, 4),
            IVec2::new(0, 4),
        ],
        5,
        10,
    )
    .unwrap();
    assert!(!blocks.intersects(&far_y), "the Y slab still rejects");
}

#[test]
fn identical_polygons_overlap() {
    let a = square(0, 0, 6);
    let b = square(0, 0, 6);
    assert!(a.intersects(&b));
}

#[test]
fn intersection_is_symmetric_over_a_table() {
    let shapes = [
        Shape::cuboid(p(0, 0, 0), p(4, 4, 4)),
        Shape::cuboid(p(4, 4, 4), p(8, 8, 8)),
        Shape::cuboid(p(2, 2, 2), p(6, 6, 6)),
        square(0, 0, 4),
        square(2, 2, 4),
        square(4, 0, 4),
        Shape::polygon(
            vec![IVec2::new(0, 0), IVec2::new(8, 0), IVec2::new(4, 8)],
            0,
            10,
        )
        .unwrap(),
    ];
    for a in &shapes {
        for b in &shapes {
            assert_eq!(a.intersects(b), b.intersects(a), "{a:?} vs {b:?}");
        }
    }
}

#[test]
fn intersecting_regions_skips_global_regions() {
    let subject = region("subject", Shape::cuboid(p(0, 0, 0), p(4, 4, 4)));
    let overlapping = region("overlap", Shape::cuboid(p(2, 2, 2), p(6, 6, 6)));
    let away = region("away", Shape::cuboid(p(10, 10, 10), p(12, 12, 12)));
    let global = Region::global();
    let regions = [&overlapping, &away, &global];

    let found = subject.intersecting_regions(regions);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id.as_str(), "overlap");

    assert!(global.intersecting_regions(regions).is_empty());
}

#[test]
fn overlapping_crossing_bands_have_no_vertex_inside() {
    let horizontal = Shape::cuboid(p(-2, 0, -1), p(2, 0, 1));
    let vertical = Shape::cuboid(p(-1, 0, -2), p(1, 0, 2));
    assert!(horizontal.intersects(&vertical));
    assert!(vertical.intersects(&horizontal));
}

#[test]
fn concave_polygon_overlap_uses_even_odd_interior() {
    let l_shape = Shape::polygon(
        vec![
            IVec2::new(0, 0),
            IVec2::new(4, 0),
            IVec2::new(4, 2),
            IVec2::new(2, 2),
            IVec2::new(2, 4),
            IVec2::new(0, 4),
        ],
        0,
        10,
    )
    .unwrap();
    let inside_the_arm = square(1, 1, 2);
    let only_in_the_notch = Shape::polygon(
        vec![
            IVec2::new(3, 3),
            IVec2::new(5, 3),
            IVec2::new(5, 5),
            IVec2::new(3, 5),
        ],
        0,
        10,
    )
    .unwrap();

    assert!(l_shape.intersects(&inside_the_arm));
    assert!(inside_the_arm.intersects(&l_shape));
    assert!(!l_shape.intersects(&only_in_the_notch));
    assert!(!only_in_the_notch.intersects(&l_shape));
}
