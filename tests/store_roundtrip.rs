//! W1-F: native encoding and `regions.yml` import/export round-trips.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use sunrise_worldguard::flag::state::{FlagValue, Location, RegionGroup, State};
use sunrise_worldguard::geom::{BlockPos, IVec2};
use sunrise_worldguard::ids::{RegionId, WorldId};
use sunrise_worldguard::region::{Domains, Region, Shape};
use sunrise_worldguard::store::RegionStore;
use sunrise_worldguard::store::native::{self, NativeStore};
use sunrise_worldguard::store::yaml::{self, FlagKind, YamlStore};

fn fixtures() -> Vec<Region> {
    let mut spawn = Region::new(
        RegionId::new("spawn").unwrap(),
        Shape::cuboid(BlockPos::new(0, 0, 0), BlockPos::new(9, 9, 9)),
    );
    spawn.priority = 5;
    spawn
        .flags
        .insert("build".to_owned(), FlagValue::State(State::Allow));
    spawn
        .flags
        .insert("allow-tamed-spawns".to_owned(), FlagValue::Bool(true));
    spawn
        .flags
        .insert("max-priority".to_owned(), FlagValue::Int(-7));
    spawn
        .flags
        .insert("speed".to_owned(), FlagValue::float(1.5));
    spawn.flags.insert(
        "greeting".to_owned(),
        FlagValue::Text("hello: world".to_owned()),
    );
    spawn.flags.insert(
        "deny-spawn".to_owned(),
        FlagValue::Set(
            [
                FlagValue::Text("minecraft:creeper".to_owned()),
                FlagValue::Text("minecraft:zombie".to_owned()),
                FlagValue::Int(3),
            ]
            .into_iter()
            .collect::<BTreeSet<_>>(),
        ),
    );
    spawn.flags.insert(
        "spawn".to_owned(),
        FlagValue::Location(Location {
            world: WorldId::new("minecraft:overworld"),
            x: 1.0,
            y: 2.0,
            z: 3.0,
            yaw: 90.0,
            pitch: 10.0,
        }),
    );
    spawn.flags.insert(
        "vector".to_owned(),
        FlagValue::Vector(BlockPos::new(1, 2, 3)),
    );
    spawn.flags.insert(
        "weather-lock".to_owned(),
        FlagValue::Registry("minecraft:rain".to_owned()),
    );
    spawn
        .groups
        .insert("build-group".to_owned(), RegionGroup::Members);
    spawn.owners.players.insert("alice".to_owned());
    spawn
        .owners
        .unique_ids
        .insert(0x123e_4567_e89b_12d3_a456_4266_1417_4000);
    spawn.members.groups.insert("builders".to_owned());

    let mut market = Region::new(
        RegionId::new("market").unwrap(),
        Shape::polygon(
            vec![IVec2::new(0, 0), IVec2::new(4, 0), IVec2::new(0, 4)],
            60,
            70,
        )
        .unwrap(),
    );
    market.priority = 0;

    let mut stall = Region::new(
        RegionId::new("stall").unwrap(),
        Shape::cuboid(BlockPos::new(1, 1, 1), BlockPos::new(2, 2, 2)),
    );
    stall.priority = 1;
    stall.parent = Some(RegionId::new("market").unwrap());

    let mut global = Region::global();
    global
        .flags
        .insert("pvp".to_owned(), FlagValue::State(State::Deny));

    vec![spawn, market, stall, global]
}

fn kind(flag: &str) -> Option<FlagKind> {
    Some(match flag {
        "build" | "pvp" => FlagKind::State,
        "allow-tamed-spawns" => FlagKind::Bool,
        "max-priority" => FlagKind::Int,
        "speed" => FlagKind::Float,
        "greeting" => FlagKind::Text,
        "deny-spawn" => FlagKind::Set,
        "spawn" => FlagKind::Location,
        "vector" => FlagKind::Vector,
        "weather-lock" => FlagKind::Registry,
        _ => return None,
    })
}

#[test]
fn native_round_trips_every_shape_and_flag_class() {
    let regions = fixtures();
    let bytes = native::encode(&regions);
    let decoded = native::decode(&bytes).unwrap();
    assert_eq!(decoded, regions);
}

#[test]
fn native_rejects_a_foreign_or_truncated_file() {
    assert!(native::decode(b"not a region file").is_err());
    let bytes = native::encode(&fixtures());
    assert!(native::decode(&bytes[..bytes.len() - 1]).is_err());
}

#[test]
fn native_store_round_trips_per_world() {
    let root = temp_dir("native");
    let store = NativeStore::new(&root);
    let world = WorldId::new("minecraft:overworld");
    let regions = fixtures();

    store.save(&world, &regions).unwrap();
    assert_eq!(store.load(&world).unwrap(), regions);
    assert_eq!(store.load(&WorldId::new("missing")).unwrap(), Vec::new());

    fs::remove_dir_all(root).ok();
}

#[test]
fn yaml_import_reads_the_upstream_schema_and_preserves_unknown_keys() {
    let document = yaml::import_with(FIXTURE, kind).unwrap();
    assert_eq!(document.regions.len(), 4);

    let spawn = document
        .regions
        .iter()
        .find(|region| region.id.as_str() == "spawn")
        .unwrap();
    assert_eq!(spawn.priority, 3);
    assert_eq!(
        spawn.flags.get("build"),
        Some(&FlagValue::State(State::Allow))
    );
    assert_eq!(
        spawn.flags.get("allow-tamed-spawns"),
        Some(&FlagValue::Bool(true))
    );
    assert_eq!(spawn.flags.get("max-priority"), Some(&FlagValue::Int(12)));
    assert_eq!(spawn.flags.get("speed"), Some(&FlagValue::float(1.5)));
    assert_eq!(
        spawn.flags.get("greeting"),
        Some(&FlagValue::Text("hello: world".to_owned()))
    );
    assert!(matches!(
        spawn.flags.get("deny-spawn"),
        Some(FlagValue::Set(values)) if values.len() == 2
    ));
    assert!(matches!(
        spawn.flags.get("spawn"),
        Some(FlagValue::Location(location)) if location.world.as_str() == "minecraft:overworld"
    ));
    assert_eq!(
        spawn.flags.get("vector"),
        Some(&FlagValue::Vector(BlockPos::new(1, 2, 3)))
    );
    assert_eq!(
        spawn.flags.get("weather-lock"),
        Some(&FlagValue::Registry("minecraft:rain".to_owned()))
    );
    assert_eq!(spawn.group("build"), Some(RegionGroup::Members));
    assert!(spawn.owners.contains_player("alice"));
    assert!(spawn.members.contains_group("builders"));

    let market = document
        .regions
        .iter()
        .find(|region| region.id.as_str() == "market")
        .unwrap();
    assert!(matches!(market.shape, Shape::Poly2d { .. }));

    let stall = document
        .regions
        .iter()
        .find(|region| region.id.as_str() == "stall")
        .unwrap();
    assert_eq!(
        stall.parent.as_ref().map(RegionId::as_str),
        Some("market"),
        "parent resolved in the second pass"
    );

    assert!(document.unknown_root.contains_key("custom-root"));
    assert!(
        document
            .unknown_regions
            .get(&RegionId::new("spawn").unwrap())
            .is_some_and(|keys| keys.contains_key("unknown-region-key"))
    );

    let exported = document.export();
    assert!(exported.contains("unknown-region-key"));
    assert!(exported.contains("custom-root"));

    let reimported = yaml::import_with(&exported, kind).unwrap();
    assert_eq!(reimported.regions, document.regions);
    assert_eq!(reimported.unknown_root, document.unknown_root);
    assert_eq!(reimported.unknown_regions, document.unknown_regions);
}

#[test]
fn yaml_export_round_trips_every_shape_and_flag_class() {
    let regions = fixtures();
    let text = yaml::export(&regions);
    let imported = yaml::import_with(&text, kind).unwrap();
    assert_eq!(by_id(&imported.regions), by_id(&regions));
}

fn by_id(regions: &[Region]) -> Vec<&Region> {
    let mut sorted: Vec<&Region> = regions.iter().collect();
    sorted.sort_by(|a, b| a.id.cmp(&b.id));
    sorted
}

#[test]
fn yaml_export_can_be_read_without_a_registry() {
    let regions = fixtures();
    let text = yaml::export(&regions);
    let imported = yaml::import(&text).unwrap();
    assert_eq!(imported.regions.len(), regions.len());
    let spawn = imported
        .regions
        .iter()
        .find(|region| region.id.as_str() == "spawn")
        .unwrap();
    // Structural shapes are unambiguous; text that looks like a state is not.
    assert!(imported.regions.iter().any(|region| region.id.is_global()));
    assert!(matches!(spawn.shape, Shape::Cuboid { .. }));
}

#[test]
fn yaml_store_round_trips_per_world() {
    let root = temp_dir("yaml");
    let store = YamlStore::new(&root);
    let world = WorldId::new("minecraft:overworld");
    let regions = fixtures();

    store.save(&world, &regions).unwrap();
    let loaded = store.load(&world).unwrap();
    assert_eq!(loaded.len(), regions.len());
    assert!(loaded.iter().any(|region| region.id.as_str() == "stall"));
    assert_eq!(store.load(&WorldId::new("missing")).unwrap(), Vec::new());
    assert!(
        store
            .path(&world)
            .ends_with("minecraft_overworld/regions.yml")
    );

    fs::remove_dir_all(root).ok();
}

#[test]
fn yaml_rejects_unknown_region_types() {
    let error = yaml::import("regions:\n  odd:\n    type: sphere\n    priority: 0\n").unwrap_err();
    assert!(error.to_string().contains("sphere"));
}

#[test]
fn domains_survive_the_yaml_round_trip() {
    let mut region = Region::new(
        RegionId::new("owned").unwrap(),
        Shape::cuboid(BlockPos::ZERO, BlockPos::ONE),
    );
    region.owners = Domains {
        players: ["alice".to_owned()].into_iter().collect(),
        unique_ids: [7_u128].into_iter().collect(),
        groups: ["admins".to_owned()].into_iter().collect(),
    };
    region.members = Domains {
        players: BTreeSet::new(),
        unique_ids: BTreeSet::new(),
        groups: ["builders".to_owned()].into_iter().collect(),
    };
    let imported = yaml::import(&yaml::export(&[region.clone()])).unwrap();
    assert_eq!(imported.regions[0].owners, region.owners);
    assert_eq!(imported.regions[0].members, region.members);
}

#[test]
fn yaml_flow_maps_are_accepted_for_corners() {
    let text = "regions:\n  box:\n    type: cuboid\n    min: {x: 1, y: 2, z: 3}\n    max: [4, 5, 6]\n    priority: 0\n    flags: {}\n    owners: {}\n    members: {}\n";
    let document = yaml::import(text).unwrap();
    assert_eq!(
        document.regions[0].shape,
        Shape::cuboid(BlockPos::new(1, 2, 3), BlockPos::new(4, 5, 6))
    );
}

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    std::env::temp_dir().join(format!(
        "sunrise-worldguard-{label}-{}-{nanos}",
        std::process::id()
    ))
}

const FIXTURE: &str = r#"
custom-root: 7
regions:
  spawn:
    type: cuboid
    min: {x: 0, y: 0, z: 0}
    max: {x: 4, y: 4, z: 4}
    priority: 3
    flags:
      build: allow
      allow-tamed-spawns: true
      max-priority: 12
      speed: 1.5
      greeting: "hello: world"
      deny-spawn: [minecraft:zombie, minecraft:creeper]
      spawn:
        world: minecraft:overworld
        x: 1.0
        y: 2.0
        z: 3.0
        yaw: 90.0
        pitch: 10.0
      vector: {x: 1, y: 2, z: 3}
      weather-lock: minecraft:rain
      build-group: members
    owners:
      players: [Alice]
      unique-ids: ['123e4567-e89b-12d3-a456-426614174000']
    members:
      groups: [builders]
    unknown-region-key: {a: 1}
  market:
    type: poly2d
    min-y: 60
    max-y: 70
    points:
    - x: 0
      z: 0
    - x: 4
      z: 0
    - x: 0
      z: 4
    priority: 0
    flags: {}
    owners: {}
    members: {}
  stall:
    type: cuboid
    min: {x: 1, y: 1, z: 1}
    max: {x: 2, y: 2, z: 2}
    priority: 1
    flags: {}
    owners: {}
    members: {}
    parent: market
  __global__:
    type: global
    priority: 0
    flags: {pvp: deny}
    owners: {}
    members: {}
"#;
