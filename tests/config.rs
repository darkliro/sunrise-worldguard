//! W1-E: upstream keys, defaults and world-to-global inheritance.

use std::collections::BTreeSet;

use sunrise_worldguard::config::{
    ConfigOverrides, KEYS, Setting, SettingKind, WorldConfig, key_spec, parse_setting,
};

#[test]
fn every_upstream_key_is_declared_once() {
    assert_eq!(KEYS.len(), 122, "upstream declares 122 world keys");
    let mut keys = BTreeSet::new();
    for spec in KEYS {
        assert!(!spec.key.is_empty());
        assert!(keys.insert(spec.key), "duplicate key {}", spec.key);
    }
    for key in [
        "regions.enable",
        "regions.max-claim-volume",
        "regions.max-region-count-per-player.default",
        "regions.location-flags-only-inside-regions",
        "protection.use-max-priority-association",
        "fire.disable-all-fire-spread",
        "dynamics.disable-sculk-growth",
        "weather.always-thundering",
        "mobs.block-creature-spawn",
        "build-permission-nodes.deny-message",
        "event-handling.interaction-whitelist",
        "sniffer-egg.disable-player-trampling",
    ] {
        assert!(keys.contains(key), "missing upstream key {key}");
    }
    assert!(key_spec("blacklist.logging.database.dsn").is_none());
}

#[test]
fn defaults_match_upstream() {
    let config = WorldConfig::default();
    assert!(config.use_regions);
    assert!(!config.high_freq_flags);
    assert!(!config.bounded_location_flags);
    assert!(!config.use_max_priority_association);
    assert_eq!(config.max_claim_volume, 30_000);
    assert_eq!(config.max_region_count_per_player, 7);
    assert!(!config.claim_only_inside_existing_regions);
    assert_eq!(config.set_parent_on_claim, "");
    assert!(!config.build_permissions);
    assert_eq!(
        config.build_permission_deny_message,
        "&eSorry, but you are not permitted to do that here."
    );
    assert_eq!(config.region_wand, "minecraft:leather");
    assert_eq!(config.sponge_radius, 3);
    assert!(config.allow_tamed_spawns);
    assert!(config.block_plugin_spawning);
    assert!(config.summary_on_start);
    assert!(config.op_permissions);
    assert!(config.disable_sign_chest_protection_check);
    assert!(config.break_denied_hoppers);
    assert!(!config.disable_fire_spread);
    assert!(config.block_potions.is_empty());
    assert!(config.block_creature_spawn.is_empty());
}

#[test]
fn key_table_types_match_the_typed_accessors() {
    let config = WorldConfig::default();
    for spec in KEYS {
        let value = config
            .get(spec.key)
            .unwrap_or_else(|| panic!("no value for {}", spec.key));
        assert_eq!(value.kind(), spec.kind, "type of {}", spec.key);
    }
    assert_eq!(config.get_bool("regions.enable"), Some(true));
    assert_eq!(config.get_int("regions.max-claim-volume"), Some(30_000));
    assert_eq!(
        config.get_string("regions.wand").as_deref(),
        Some("minecraft:leather")
    );
    assert_eq!(
        config.get_set("mobs.block-creature-spawn"),
        Some(BTreeSet::new())
    );
    assert_eq!(config.get_bool("no.such.key"), None);
}

#[test]
fn a_single_override_changes_only_that_key() {
    let global = WorldConfig::default();
    let mut overrides = ConfigOverrides::new();
    overrides
        .set("regions.max-claim-volume", Setting::Int(64))
        .unwrap();

    let world = overrides.resolve(&global).unwrap();
    assert_eq!(world.max_claim_volume, 64);
    assert_eq!(
        world.max_region_count_per_player,
        global.max_region_count_per_player
    );
    assert_eq!(world.use_regions, global.use_regions);
    assert_eq!(overrides.len(), 1);
}

#[test]
fn unset_keys_inherit_the_global_config() {
    let global = WorldConfig {
        use_regions: false,
        disable_fire_spread: true,
        set_parent_on_claim: "template".to_owned(),
        ..WorldConfig::default()
    };

    let mut overrides = ConfigOverrides::new();
    overrides
        .set("regions.enable", Setting::Bool(true))
        .unwrap();

    let world = overrides.resolve(&global).unwrap();
    assert!(world.use_regions, "the override wins");
    assert!(world.disable_fire_spread, "unset keys inherit");
    assert_eq!(world.set_parent_on_claim, "template");
}

#[test]
fn overrides_reject_unknown_keys_and_wrong_types() {
    let mut overrides = ConfigOverrides::new();
    assert!(overrides.set("regions.bogus", Setting::Bool(true)).is_err());
    assert!(
        overrides
            .set("regions.max-claim-volume", Setting::Bool(true))
            .is_err()
    );
    assert!(overrides.get("regions.enable").is_none());
}

#[test]
fn textual_values_parse_by_declared_type() {
    assert_eq!(
        parse_setting("regions.enable", "no").unwrap(),
        Setting::Bool(false)
    );
    assert_eq!(
        parse_setting("regions.max-claim-volume", "42").unwrap(),
        Setting::Int(42)
    );
    assert_eq!(
        parse_setting("regions.wand", "minecraft:stick").unwrap(),
        Setting::Text("minecraft:stick".to_owned())
    );
    let set = parse_setting(
        "mobs.block-creature-spawn",
        "minecraft:zombie, minecraft:creeper",
    )
    .unwrap()
    .as_set()
    .unwrap()
    .clone();
    assert_eq!(
        set,
        ["minecraft:creeper", "minecraft:zombie"]
            .into_iter()
            .map(str::to_owned)
            .collect::<BTreeSet<_>>()
    );
    assert!(parse_setting("regions.max-claim-volume", "lots").is_err());
    assert!(parse_setting("regions.enable", "maybe").is_err());
}

#[test]
fn applying_a_setting_matches_its_declared_kind() {
    let mut config = WorldConfig::default();
    config
        .apply("regions.enable", &Setting::Bool(false))
        .unwrap();
    assert!(!config.use_regions);
    assert!(config.apply("regions.enable", &Setting::Int(1)).is_err());

    let mut overrides = ConfigOverrides::new();
    overrides.set_str("regions.max-claim-volume", "12").unwrap();
    assert_eq!(
        overrides.get("regions.max-claim-volume"),
        Some(&Setting::Int(12))
    );
    assert_eq!(
        overrides.keys().collect::<Vec<_>>(),
        ["regions.max-claim-volume"]
    );
}

#[test]
fn groups_follow_the_upstream_namespaces() {
    assert_eq!(key_spec("regions.enable").unwrap().group, "regions");
    assert_eq!(
        key_spec("player-damage.disable-fall-damage").unwrap().group,
        "player-damage"
    );
    assert_eq!(
        key_spec("dynamics.disable-sculk-growth").unwrap().group,
        "dynamics"
    );
    assert_eq!(SettingKind::Set.as_str(), "string set");
}
