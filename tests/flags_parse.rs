use sunrise_worldguard::flag::state::Location;
use sunrise_worldguard::flag::{
    FlagType, FlagValue, ParseContext, State, all, count, fuzzy_match, get, marshal, parse,
    parse_with,
};
use sunrise_worldguard::ids::WorldId;

const EXPECTED: &[(&str, &str, &str, &str)] = &[
    ("passthrough", "StateFlag", "false", "ALL"),
    ("nonplayer-protection-domains", "SetFlag", "null", "ALL"),
    ("build", "BuildFlag", "true", "ALL"),
    ("block-break", "StateFlag", "false", "ALL"),
    ("block-place", "StateFlag", "false", "ALL"),
    ("use", "StateFlag", "false", "ALL"),
    ("interact", "StateFlag", "false", "ALL"),
    ("damage-animals", "StateFlag", "false", "ALL"),
    ("pvp", "StateFlag", "false", "ALL"),
    ("sleep", "StateFlag", "false", "ALL"),
    ("respawn-anchors", "StateFlag", "false", "ALL"),
    ("tnt", "StateFlag", "false", "ALL"),
    ("chest-access", "StateFlag", "false", "ALL"),
    ("vehicle-place", "StateFlag", "false", "ALL"),
    ("vehicle-destroy", "StateFlag", "false", "ALL"),
    ("lighter", "StateFlag", "false", "ALL"),
    ("ride", "StateFlag", "false", "ALL"),
    ("potion-splash", "StateFlag", "false", "ALL"),
    ("item-frame-rotation", "StateFlag", "false", "ALL"),
    ("block-trampling", "StateFlag", "false", "ALL"),
    ("firework-damage", "StateFlag", "false", "ALL"),
    ("use-anvil", "StateFlag", "false", "ALL"),
    ("use-dripleaf", "StateFlag", "false", "ALL"),
    ("wind-charge-burst", "StateFlag", "false", "ALL"),
    ("item-pickup", "StateFlag", "true", "ALL"),
    ("item-drop", "StateFlag", "true", "ALL"),
    ("exp-drops", "StateFlag", "true", "ALL"),
    ("mob-damage", "StateFlag", "true", "ALL"),
    ("creeper-explosion", "StateFlag", "true", "ALL"),
    ("enderdragon-block-damage", "StateFlag", "true", "ALL"),
    ("ghast-fireball", "StateFlag", "true", "ALL"),
    ("other-explosion", "StateFlag", "true", "ALL"),
    ("breeze-charge-explosion", "StateFlag", "true", "ALL"),
    ("wither-damage", "StateFlag", "true", "ALL"),
    ("enderman-grief", "StateFlag", "true", "ALL"),
    ("snowman-trails", "StateFlag", "true", "ALL"),
    ("ravager-grief", "StateFlag", "true", "ALL"),
    ("entity-painting-destroy", "StateFlag", "true", "ALL"),
    ("entity-item-frame-destroy", "StateFlag", "true", "ALL"),
    ("mob-spawning", "StateFlag", "true", "ALL"),
    ("deny-spawn", "SetFlag", "null", "ALL"),
    ("pistons", "StateFlag", "true", "ALL"),
    ("fire-spread", "StateFlag", "true", "ALL"),
    ("lava-fire", "StateFlag", "true", "ALL"),
    ("lightning", "StateFlag", "true", "ALL"),
    ("snow-fall", "StateFlag", "true", "ALL"),
    ("snow-melt", "StateFlag", "true", "ALL"),
    ("ice-form", "StateFlag", "true", "ALL"),
    ("ice-melt", "StateFlag", "true", "ALL"),
    ("frosted-ice-melt", "StateFlag", "true", "ALL"),
    ("frosted-ice-form", "StateFlag", "false", "ALL"),
    ("mushroom-growth", "StateFlag", "true", "ALL"),
    ("leaf-decay", "StateFlag", "true", "ALL"),
    ("grass-growth", "StateFlag", "true", "ALL"),
    ("mycelium-spread", "StateFlag", "true", "ALL"),
    ("vine-growth", "StateFlag", "true", "ALL"),
    ("rock-growth", "StateFlag", "true", "ALL"),
    ("sculk-growth", "StateFlag", "true", "ALL"),
    ("crop-growth", "StateFlag", "true", "ALL"),
    ("soil-dry", "StateFlag", "true", "ALL"),
    ("coral-fade", "StateFlag", "true", "ALL"),
    ("copper-fade", "StateFlag", "true", "ALL"),
    ("water-flow", "StateFlag", "true", "ALL"),
    ("lava-flow", "StateFlag", "true", "ALL"),
    ("moisture-change", "StateFlag", "true", "ALL"),
    ("lava-harden", "StateFlag", "true", "ALL"),
    ("weather-lock", "RegistryFlag", "null", "ALL"),
    ("time-lock", "StringFlag", "null", "ALL"),
    ("send-chat", "StateFlag", "true", "ALL"),
    ("receive-chat", "StateFlag", "true", "ALL"),
    ("blocked-cmds", "SetFlag", "null", "ALL"),
    ("allowed-cmds", "SetFlag", "null", "ALL"),
    ("teleport", "LocationFlag", "null", "ALL"),
    ("spawn", "LocationFlag", "null", "MEMBERS"),
    ("teleport-message", "StringFlag", "null", "ALL"),
    ("invincible", "StateFlag", "false", "ALL"),
    ("fall-damage", "StateFlag", "true", "ALL"),
    ("natural-health-regen", "StateFlag", "true", "ALL"),
    ("natural-hunger-drain", "StateFlag", "true", "ALL"),
    ("entry", "StateFlag", "true", "NON_MEMBERS"),
    ("exit", "StateFlag", "true", "NON_MEMBERS"),
    ("exit-override", "BooleanFlag", "null", "ALL"),
    ("exit-via-teleport", "StateFlag", "true", "ALL"),
    ("enderpearl", "StateFlag", "true", "ALL"),
    ("chorus-fruit-teleport", "StateFlag", "true", "ALL"),
    ("greeting", "StringFlag", "null", "ALL"),
    ("farewell", "StringFlag", "null", "ALL"),
    ("greeting-title", "StringFlag", "null", "ALL"),
    ("farewell-title", "StringFlag", "null", "ALL"),
    ("notify-enter", "BooleanFlag", "null", "ALL"),
    ("notify-leave", "BooleanFlag", "null", "ALL"),
    ("game-mode", "RegistryFlag", "null", "ALL"),
    ("heal-delay", "IntegerFlag", "null", "ALL"),
    ("heal-amount", "IntegerFlag", "null", "ALL"),
    ("heal-min-health", "DoubleFlag", "null", "ALL"),
    ("heal-max-health", "DoubleFlag", "null", "ALL"),
    ("feed-delay", "IntegerFlag", "null", "ALL"),
    ("feed-amount", "IntegerFlag", "null", "ALL"),
    ("feed-min-hunger", "IntegerFlag", "null", "ALL"),
    ("feed-max-hunger", "IntegerFlag", "null", "ALL"),
    ("deny-message", "StringFlag", "null", "ALL"),
    ("entry-deny-message", "StringFlag", "null", "ALL"),
    ("exit-deny-message", "StringFlag", "null", "ALL"),
];

fn default_text(value: &Option<FlagValue>) -> &'static str {
    match value {
        None => "null",
        Some(FlagValue::State(State::Allow)) => "true",
        Some(FlagValue::State(State::Deny)) => "false",
        Some(other) => panic!("unexpected default {other:?}"),
    }
}

fn group_text(value: sunrise_worldguard::flag::RegionGroup) -> &'static str {
    use sunrise_worldguard::flag::RegionGroup::*;
    match value {
        All => "ALL",
        Members => "MEMBERS",
        NonMembers => "NON_MEMBERS",
        Owners => "OWNERS",
        NonOwners => "NON_OWNERS",
        None => "NONE",
    }
}

#[test]
fn registry_matches_the_ledger() {
    assert_eq!(count(), 103);
    assert_eq!(EXPECTED.len(), 103);
    assert_eq!(all().len(), EXPECTED.len());

    for (name, kind, default, group) in EXPECTED {
        let spec = get(name).unwrap_or_else(|| panic!("missing flag {name}"));
        assert_eq!(spec.kind.as_str(), *kind, "type of {name}");
        assert_eq!(
            default_text(&spec.default),
            default_text_of(default),
            "default of {name}"
        );
        assert_eq!(
            group_text(spec.group_default),
            *group,
            "group default of {name}"
        );
        assert_eq!(
            fuzzy_match(name).map(|found| found.name),
            Some(*name),
            "fuzzy lookup of {name}"
        );
    }
}

fn default_text_of(default: &str) -> &'static str {
    match default {
        "null" => "null",
        "true" => "true",
        "false" => "false",
        other => panic!("unknown default in table: {other}"),
    }
}

#[test]
fn names_are_unique_and_group_flags_are_not_registered() {
    let mut names: Vec<&str> = all().iter().map(|spec| spec.name).collect();
    names.sort_unstable();
    let unique = names.len();
    names.dedup();
    assert_eq!(names.len(), unique, "duplicate flag names");
    assert!(get("build-group").is_none());
    assert!(fuzzy_match("buildgroup").is_none());
}

#[test]
fn fuzzy_match_strips_hyphens_and_ignores_case() {
    assert_eq!(
        fuzzy_match("blockplace").map(|spec| spec.name),
        Some("block-place")
    );
    assert_eq!(
        fuzzy_match("BlockPlace").map(|spec| spec.name),
        Some("block-place")
    );
    assert_eq!(
        fuzzy_match("BLOCK-PLACE").map(|spec| spec.name),
        Some("block-place")
    );
    assert!(fuzzy_match("block").is_none(), "no prefix matching");
    assert!(fuzzy_match("nope").is_none());
}

#[test]
fn state_flags_round_trip() {
    let spec = get("pvp").unwrap();
    assert_eq!(
        parse(spec, "allow").unwrap(),
        Some(FlagValue::State(State::Allow))
    );
    assert_eq!(
        parse(spec, "DENY").unwrap(),
        Some(FlagValue::State(State::Deny))
    );
    assert_eq!(parse(spec, "none").unwrap(), None);
    assert!(parse(spec, "maybe").is_err());

    assert_eq!(marshal(&FlagValue::State(State::Allow)), "allow");
    assert_eq!(marshal(&FlagValue::State(State::Deny)), "deny");
}

#[test]
fn build_flag_uses_state_syntax() {
    let spec = get("build").unwrap();
    assert_eq!(spec.kind, FlagType::BuildFlag);
    assert_eq!(
        parse(spec, "allow").unwrap(),
        Some(FlagValue::State(State::Allow))
    );
    assert_eq!(parse(spec, "none").unwrap(), None);
}

#[test]
fn boolean_flags_accept_every_spelling() {
    let spec = get("exit-override").unwrap();
    for input in ["true", "YES", "on", "1"] {
        assert_eq!(
            parse(spec, input).unwrap(),
            Some(FlagValue::Bool(true)),
            "{input}"
        );
    }
    for input in ["false", "NO", "off", "0"] {
        assert_eq!(
            parse(spec, input).unwrap(),
            Some(FlagValue::Bool(false)),
            "{input}"
        );
    }
    assert!(parse(spec, "maybe").is_err());
    assert_eq!(marshal(&FlagValue::Bool(true)), "true");
}

#[test]
fn numeric_flags_round_trip() {
    let integer = get("heal-delay").unwrap();
    assert_eq!(parse(integer, "20").unwrap(), Some(FlagValue::Int(20)));
    assert!(parse(integer, "1.5").is_err());
    assert_eq!(marshal(&FlagValue::Int(20)), "20");

    let double = get("heal-min-health").unwrap();
    assert_eq!(parse(double, "3.5").unwrap(), Some(FlagValue::float(3.5)));
    assert!(parse(double, "x").is_err());
    assert_eq!(marshal(&FlagValue::float(3.5)), "3.5");
}

#[test]
fn string_flags_decode_newline_escapes() {
    let spec = get("greeting").unwrap();
    assert_eq!(
        parse(spec, "Welcome\\nto spawn").unwrap(),
        Some(FlagValue::Text("Welcome\nto spawn".to_owned()))
    );
    assert_eq!(
        marshal(&FlagValue::Text("Welcome\nto spawn".to_owned())),
        "Welcome\\nto spawn"
    );
}

#[test]
fn set_flags_round_trip_text_and_registry_elements() {
    let text = get("blocked-cmds").unwrap();
    let parsed = parse(text, " /spawn , /home ").unwrap().unwrap();
    assert_eq!(
        parsed,
        FlagValue::Set(
            [
                FlagValue::Text("/spawn".to_owned()),
                FlagValue::Text("/home".to_owned()),
            ]
            .into_iter()
            .collect()
        )
    );
    assert_eq!(marshal(&parsed), "/home,/spawn");

    let registry = get("deny-spawn").unwrap();
    assert_eq!(
        parse(registry, "minecraft:zombie,minecraft:creeper")
            .unwrap()
            .unwrap(),
        FlagValue::Set(
            [
                FlagValue::Registry("minecraft:zombie".to_owned()),
                FlagValue::Registry("minecraft:creeper".to_owned()),
            ]
            .into_iter()
            .collect()
        )
    );
}

#[test]
fn location_flags_accept_here_and_explicit_coordinates() {
    let spec = get("teleport").unwrap();
    let world = WorldId::new("minecraft:overworld");
    let here = Location {
        world: world.clone(),
        x: 1.5,
        y: 64.0,
        z: -2.5,
        yaw: 90.0,
        pitch: 10.0,
    };
    let context = ParseContext {
        here: Some(&here),
        world: Some(&world),
        registry: None,
    };

    assert_eq!(
        parse_with(spec, "here", &context).unwrap(),
        Some(FlagValue::Location(here.clone()))
    );
    assert_eq!(
        parse_with(spec, "-1,64,3", &context).unwrap(),
        Some(FlagValue::Location(Location {
            world: world.clone(),
            x: -1.0,
            y: 64.0,
            z: 3.0,
            yaw: 0.0,
            pitch: 0.0,
        }))
    );
    assert_eq!(
        marshal(&FlagValue::Location(here.clone())),
        "1.5,64,-2.5,90,10"
    );
    assert!(parse(spec, "here").is_err(), "here needs a location");
    assert!(parse_with(spec, "1,2", &context).is_err());
}

#[test]
fn registry_flags_round_trip_and_validate() {
    let weather = get("weather-lock").unwrap();
    assert_eq!(
        parse(weather, "clear").unwrap(),
        Some(FlagValue::Registry("clear".to_owned()))
    );
    assert_eq!(marshal(&FlagValue::Registry("clear".to_owned())), "clear");

    let mode = get("game-mode").unwrap();
    assert_eq!(
        parse(mode, "CREATIVE").unwrap(),
        Some(FlagValue::Registry("creative".to_owned()))
    );
    assert!(parse(weather, "not a registry id").is_err());
}

#[test]
fn vector_parser_accepts_here_and_coordinates() {
    let spec = get("teleport").unwrap();
    let world = WorldId::new("minecraft:overworld");
    let here = Location {
        world: world.clone(),
        x: 1.0,
        y: 64.0,
        z: -2.0,
        yaw: 0.0,
        pitch: 0.0,
    };
    let context = ParseContext {
        here: Some(&here),
        world: Some(&world),
        registry: None,
    };
    assert_eq!(
        sunrise_worldguard::flag::parse_vector(spec, "here", &context).unwrap(),
        Some(FlagValue::Vector(sunrise_worldguard::geom::BlockPos::new(
            1, 64, -2
        )))
    );
    assert_eq!(
        sunrise_worldguard::flag::parse_vector(spec, "1,2,3", &context).unwrap(),
        Some(FlagValue::Vector(sunrise_worldguard::geom::BlockPos::new(
            1, 2, 3
        )))
    );
}
