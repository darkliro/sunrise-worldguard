//! World-level configuration.
//!
//! Owner: lane **W1-E**.
//!
//! One field per upstream world-level key (`WorldConfiguration` /
//! `BukkitWorldConfiguration`), with the upstream default. The 122 fields are
//! grouped by the upstream YAML namespace. A per-world file is an
//! [`ConfigOverrides`] layer over the global [`WorldConfig`]; every unset key
//! inherits the global value. `blacklist.*` is deliberately not here: it is
//! the blacklist's own configuration, owned by W5-B.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{Error, Result};

/// The type of an upstream configuration key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingKind {
    /// A boolean switch.
    Bool,
    /// A 32-bit integer.
    Int,
    /// A string.
    Text,
    /// A set of strings, such as a block list.
    Set,
}

impl SettingKind {
    /// The type name used in diagnostics.
    pub fn as_str(self) -> &'static str {
        match self {
            SettingKind::Bool => "boolean",
            SettingKind::Int => "integer",
            SettingKind::Text => "string",
            SettingKind::Set => "string set",
        }
    }
}

/// One upstream key and its expected type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeySpec {
    /// The upstream YAML key, such as `regions.enable`.
    pub key: &'static str,
    /// The upstream section, such as `regions`.
    pub group: &'static str,
    /// The value type.
    pub kind: SettingKind,
}

/// Every upstream world-level key, in the upstream source order.
pub const KEYS: &[KeySpec] = &[
    KeySpec {
        key: "summary-on-start",
        group: "general",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "op-permissions",
        group: "general",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "build-permission-nodes.enable",
        group: "build-permission-nodes",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "build-permission-nodes.deny-message",
        group: "build-permission-nodes",
        kind: SettingKind::Text,
    },
    KeySpec {
        key: "event-handling.interaction-whitelist",
        group: "event-handling",
        kind: SettingKind::Set,
    },
    KeySpec {
        key: "event-handling.emit-block-use-at-feet",
        group: "event-handling",
        kind: SettingKind::Set,
    },
    KeySpec {
        key: "event-handling.block-entity-spawns-with-untraceable-cause",
        group: "event-handling",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "event-handling.ignore-hopper-item-move-events",
        group: "event-handling",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "event-handling.break-hoppers-on-denied-move",
        group: "event-handling",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "regions.use-paper-entity-origin",
        group: "regions",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "regions.enable",
        group: "regions",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "regions.invincibility-removes-mobs",
        group: "regions",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "regions.cancel-chat-without-recipients",
        group: "regions",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "regions.nether-portal-protection",
        group: "regions",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "regions.titles-always-use-default-times",
        group: "regions",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "regions.fake-player-build-override",
        group: "regions",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "regions.explosion-flags-block-entity-damage",
        group: "regions",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "regions.high-frequency-flags",
        group: "regions",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "regions.protect-against-liquid-flow",
        group: "regions",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "regions.wand",
        group: "regions",
        kind: SettingKind::Text,
    },
    KeySpec {
        key: "regions.max-claim-volume",
        group: "regions",
        kind: SettingKind::Int,
    },
    KeySpec {
        key: "regions.claim-only-inside-existing-regions",
        group: "regions",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "regions.set-parent-on-claim",
        group: "regions",
        kind: SettingKind::Text,
    },
    KeySpec {
        key: "regions.location-flags-only-inside-regions",
        group: "regions",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "regions.max-region-count-per-player.default",
        group: "regions",
        kind: SettingKind::Int,
    },
    KeySpec {
        key: "protection.item-durability",
        group: "protection",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "protection.remove-infinite-stacks",
        group: "protection",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "protection.disable-xp-orb-drops",
        group: "protection",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "protection.use-max-priority-association",
        group: "protection",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "gameplay.block-potions",
        group: "gameplay",
        kind: SettingKind::Set,
    },
    KeySpec {
        key: "gameplay.block-potions-overly-reliably",
        group: "gameplay",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "gameplay.disable-conduit-effects",
        group: "gameplay",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "simulation.sponge.enable",
        group: "simulation",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "simulation.sponge.radius",
        group: "simulation",
        kind: SettingKind::Int,
    },
    KeySpec {
        key: "simulation.sponge.redstone",
        group: "simulation",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "default.pumpkin-scuba",
        group: "default",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "default.disable-health-regain",
        group: "default",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "physics.no-physics-gravel",
        group: "physics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "physics.no-physics-sand",
        group: "physics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "physics.vine-like-rope-ladders",
        group: "physics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "physics.allow-portal-anywhere",
        group: "physics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "physics.disable-water-damage-blocks",
        group: "physics",
        kind: SettingKind::Set,
    },
    KeySpec {
        key: "ignition.block-tnt",
        group: "ignition",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "ignition.block-tnt-block-damage",
        group: "ignition",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "ignition.block-lighter",
        group: "ignition",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "fire.disable-lava-fire-spread",
        group: "fire",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "fire.disable-all-fire-spread",
        group: "fire",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "fire.disable-fire-spread-blocks",
        group: "fire",
        kind: SettingKind::Set,
    },
    KeySpec {
        key: "fire.lava-spread-blocks",
        group: "fire",
        kind: SettingKind::Set,
    },
    KeySpec {
        key: "mobs.block-creeper-explosions",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-creeper-block-damage",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-wither-explosions",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-wither-block-damage",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-wither-skull-explosions",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-wither-skull-block-damage",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-enderdragon-block-damage",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-enderdragon-portal-creation",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-fireball-explosions",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-fireball-block-damage",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-windcharge-explosions",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.anti-wolf-dumbness",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.allow-tamed-spawns",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.disable-enderman-griefing",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.disable-snowman-trails",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-painting-destroy",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-item-frame-destroy",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-armor-stand-destroy",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-plugin-spawning",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-above-ground-slimes",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-other-explosions",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-zombie-door-destruction",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-vehicle-entry",
        group: "mobs",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "mobs.block-creature-spawn",
        group: "mobs",
        kind: SettingKind::Set,
    },
    KeySpec {
        key: "player-damage.disable-fall-damage",
        group: "player-damage",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "player-damage.disable-lava-damage",
        group: "player-damage",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "player-damage.disable-fire-damage",
        group: "player-damage",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "player-damage.disable-lightning-damage",
        group: "player-damage",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "player-damage.disable-drowning-damage",
        group: "player-damage",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "player-damage.disable-suffocation-damage",
        group: "player-damage",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "player-damage.disable-contact-damage",
        group: "player-damage",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "player-damage.teleport-on-suffocation",
        group: "player-damage",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "player-damage.disable-void-damage",
        group: "player-damage",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "player-damage.teleport-on-void-falling",
        group: "player-damage",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "player-damage.reset-fall-on-void-teleport",
        group: "player-damage",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "player-damage.disable-explosion-damage",
        group: "player-damage",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "player-damage.disable-mob-damage",
        group: "player-damage",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "player-damage.disable-death-messages",
        group: "player-damage",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "chest-protection.enable",
        group: "chest-protection",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "chest-protection.disable-off-check",
        group: "chest-protection",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "crops.disable-creature-trampling",
        group: "crops",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "crops.disable-player-trampling",
        group: "crops",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "turtle-egg.disable-creature-trampling",
        group: "turtle-egg",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "turtle-egg.disable-player-trampling",
        group: "turtle-egg",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "sniffer-egg.disable-creature-trampling",
        group: "sniffer-egg",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "sniffer-egg.disable-player-trampling",
        group: "sniffer-egg",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "weather.prevent-lightning-strike-blocks",
        group: "weather",
        kind: SettingKind::Set,
    },
    KeySpec {
        key: "weather.disable-lightning-strike-fire",
        group: "weather",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "weather.disable-thunderstorm",
        group: "weather",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "weather.disable-weather",
        group: "weather",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "weather.disable-pig-zombification",
        group: "weather",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "weather.disable-villager-witchification",
        group: "weather",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "weather.disable-powered-creepers",
        group: "weather",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "weather.always-raining",
        group: "weather",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "weather.always-thundering",
        group: "weather",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-mushroom-spread",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-ice-melting",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-snow-melting",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-snow-formation",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-ice-formation",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-leaf-decay",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-grass-growth",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-mycelium-spread",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-vine-growth",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-rock-growth",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-sculk-growth",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-crop-growth",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-soil-dehydration",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-soil-moisture-change",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-coral-block-fade",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-copper-block-fade",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.disable-lava-harden",
        group: "dynamics",
        kind: SettingKind::Bool,
    },
    KeySpec {
        key: "dynamics.snow-fall-blocks",
        group: "dynamics",
        kind: SettingKind::Set,
    },
];

/// A typed configuration value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    /// A boolean switch.
    Bool(bool),
    /// A 32-bit integer.
    Int(i32),
    /// A string.
    Text(String),
    /// A set of strings.
    Set(BTreeSet<String>),
}

impl Setting {
    /// This value as a boolean, or `None` if it is another type.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Setting::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// This value as an integer, or `None` if it is another type.
    pub fn as_int(&self) -> Option<i32> {
        match self {
            Setting::Int(value) => Some(*value),
            _ => None,
        }
    }

    /// This value as a string, or `None` if it is another type.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Setting::Text(value) => Some(value),
            _ => None,
        }
    }

    /// This value as a string set, or `None` if it is another type.
    pub fn as_set(&self) -> Option<&BTreeSet<String>> {
        match self {
            Setting::Set(value) => Some(value),
            _ => None,
        }
    }

    /// The type of this value.
    pub fn kind(&self) -> SettingKind {
        match self {
            Setting::Bool(_) => SettingKind::Bool,
            Setting::Int(_) => SettingKind::Int,
            Setting::Text(_) => SettingKind::Text,
            Setting::Set(_) => SettingKind::Set,
        }
    }
}

/// The configuration that applies to one world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldConfig {
    // general
    pub summary_on_start: bool,
    pub op_permissions: bool,
    // build-permission-nodes
    pub build_permissions: bool,
    pub build_permission_deny_message: String,
    // event-handling
    pub interaction_whitelist: BTreeSet<String>,
    pub emit_block_use_at_feet: BTreeSet<String>,
    pub strict_entity_spawn: bool,
    pub ignore_hopper_move_events: bool,
    pub break_denied_hoppers: bool,
    // regions
    pub use_paper_entity_origin: bool,
    pub use_regions: bool,
    pub region_invincibility_removes_mobs: bool,
    pub region_cancel_empty_chat_events: bool,
    pub region_nether_portal_protection: bool,
    pub force_default_title_times: bool,
    pub fake_player_build_override: bool,
    pub explosion_flag_cancellation: bool,
    pub high_freq_flags: bool,
    pub check_liquid_flow: bool,
    pub region_wand: String,
    pub max_claim_volume: i32,
    pub claim_only_inside_existing_regions: bool,
    pub set_parent_on_claim: String,
    pub bounded_location_flags: bool,
    pub max_region_count_per_player: i32,
    // protection
    pub item_durability: bool,
    pub remove_infinite_stacks: bool,
    pub disable_exp_drops: bool,
    pub use_max_priority_association: bool,
    // gameplay
    pub block_potions: BTreeSet<String>,
    pub block_potions_always: bool,
    pub disable_conduit_effects: bool,
    // simulation
    pub simulate_sponge: bool,
    pub sponge_radius: i32,
    pub redstone_sponges: bool,
    // default
    pub pumpkin_scuba: bool,
    pub disable_health_regain: bool,
    // physics
    pub no_physics_gravel: bool,
    pub no_physics_sand: bool,
    pub rope_ladders: bool,
    pub allow_portal_anywhere: bool,
    pub prevent_water_damage: BTreeSet<String>,
    // ignition
    pub block_tnt_explosions: bool,
    pub block_tnt_block_damage: bool,
    pub block_lighter: bool,
    // fire
    pub prevent_lava_fire: bool,
    pub disable_fire_spread: bool,
    pub disable_fire_spread_blocks: BTreeSet<String>,
    pub allowed_lava_spread_over: BTreeSet<String>,
    // mobs
    pub block_creeper_explosions: bool,
    pub block_creeper_block_damage: bool,
    pub block_wither_explosions: bool,
    pub block_wither_block_damage: bool,
    pub block_wither_skull_explosions: bool,
    pub block_wither_skull_block_damage: bool,
    pub block_ender_dragon_block_damage: bool,
    pub block_ender_dragon_portal_creation: bool,
    pub block_fireball_explosions: bool,
    pub block_fireball_block_damage: bool,
    pub block_wind_charge_explosions: bool,
    pub anti_wolf_dumbness: bool,
    pub allow_tamed_spawns: bool,
    pub disable_enderman_griefing: bool,
    pub disable_snowman_trails: bool,
    pub block_entity_painting_destroy: bool,
    pub block_entity_item_frame_destroy: bool,
    pub block_entity_armor_stand_destroy: bool,
    pub block_plugin_spawning: bool,
    pub block_ground_slimes: bool,
    pub block_other_explosions: bool,
    pub block_zombie_door_destruction: bool,
    pub block_entity_vehicle_entry: bool,
    pub block_creature_spawn: BTreeSet<String>,
    // player-damage
    pub disable_fall_damage: bool,
    pub disable_lava_damage: bool,
    pub disable_fire_damage: bool,
    pub disable_lightning_damage: bool,
    pub disable_drowning_damage: bool,
    pub disable_suffocation_damage: bool,
    pub disable_contact_damage: bool,
    pub teleport_on_suffocation: bool,
    pub disable_void_damage: bool,
    pub teleport_on_void: bool,
    pub safe_fall_on_void: bool,
    pub disable_explosion_damage: bool,
    pub disable_mob_damage: bool,
    pub disable_death_messages: bool,
    // chest-protection
    pub sign_chest_protection: bool,
    pub disable_sign_chest_protection_check: bool,
    // crops
    pub disable_creature_crop_trampling: bool,
    pub disable_player_crop_trampling: bool,
    // turtle-egg
    pub disable_creature_turtle_egg_trampling: bool,
    pub disable_player_turtle_egg_trampling: bool,
    // sniffer-egg
    pub disable_creature_sniffer_egg_trampling: bool,
    pub disable_player_sniffer_egg_trampling: bool,
    // weather
    pub disallowed_lightning_blocks: BTreeSet<String>,
    pub prevent_lightning_fire: bool,
    pub disable_thunder: bool,
    pub disable_weather: bool,
    pub disable_pig_zap: bool,
    pub disable_villager_zap: bool,
    pub disable_creeper_power: bool,
    pub always_raining: bool,
    pub always_thundering: bool,
    // dynamics
    pub disable_mushroom_spread: bool,
    pub disable_ice_melting: bool,
    pub disable_snow_melting: bool,
    pub disable_snow_formation: bool,
    pub disable_ice_formation: bool,
    pub disable_leaf_decay: bool,
    pub disable_grass_growth: bool,
    pub disable_mycelium_spread: bool,
    pub disable_vine_growth: bool,
    pub disable_rock_growth: bool,
    pub disable_sculk_growth: bool,
    pub disable_crop_growth: bool,
    pub disable_soil_dehydration: bool,
    pub disable_soil_moisture_change: bool,
    pub disable_coral_block_fade: bool,
    pub disable_copper_block_fade: bool,
    pub disable_lava_harden: bool,
    pub allowed_snow_fall_over: BTreeSet<String>,
}

impl Default for WorldConfig {
    fn default() -> Self {
        Self {
            summary_on_start: true,
            op_permissions: true,
            build_permissions: false,
            build_permission_deny_message: String::from(
                "&eSorry, but you are not permitted to do that here.",
            ),
            interaction_whitelist: BTreeSet::new(),
            emit_block_use_at_feet: BTreeSet::new(),
            strict_entity_spawn: false,
            ignore_hopper_move_events: false,
            break_denied_hoppers: true,
            use_paper_entity_origin: false,
            use_regions: true,
            region_invincibility_removes_mobs: false,
            region_cancel_empty_chat_events: true,
            region_nether_portal_protection: true,
            force_default_title_times: true,
            fake_player_build_override: true,
            explosion_flag_cancellation: true,
            high_freq_flags: false,
            check_liquid_flow: false,
            region_wand: String::from("minecraft:leather"),
            max_claim_volume: 30000,
            claim_only_inside_existing_regions: false,
            set_parent_on_claim: String::from(""),
            bounded_location_flags: false,
            max_region_count_per_player: 7,
            item_durability: true,
            remove_infinite_stacks: false,
            disable_exp_drops: false,
            use_max_priority_association: false,
            block_potions: BTreeSet::new(),
            block_potions_always: false,
            disable_conduit_effects: false,
            simulate_sponge: false,
            sponge_radius: 3,
            redstone_sponges: false,
            pumpkin_scuba: false,
            disable_health_regain: false,
            no_physics_gravel: false,
            no_physics_sand: false,
            rope_ladders: false,
            allow_portal_anywhere: false,
            prevent_water_damage: BTreeSet::new(),
            block_tnt_explosions: false,
            block_tnt_block_damage: false,
            block_lighter: false,
            prevent_lava_fire: false,
            disable_fire_spread: false,
            disable_fire_spread_blocks: BTreeSet::new(),
            allowed_lava_spread_over: BTreeSet::new(),
            block_creeper_explosions: false,
            block_creeper_block_damage: false,
            block_wither_explosions: false,
            block_wither_block_damage: false,
            block_wither_skull_explosions: false,
            block_wither_skull_block_damage: false,
            block_ender_dragon_block_damage: false,
            block_ender_dragon_portal_creation: false,
            block_fireball_explosions: false,
            block_fireball_block_damage: false,
            block_wind_charge_explosions: false,
            anti_wolf_dumbness: false,
            allow_tamed_spawns: true,
            disable_enderman_griefing: false,
            disable_snowman_trails: false,
            block_entity_painting_destroy: false,
            block_entity_item_frame_destroy: false,
            block_entity_armor_stand_destroy: false,
            block_plugin_spawning: true,
            block_ground_slimes: false,
            block_other_explosions: false,
            block_zombie_door_destruction: false,
            block_entity_vehicle_entry: false,
            block_creature_spawn: BTreeSet::new(),
            disable_fall_damage: false,
            disable_lava_damage: false,
            disable_fire_damage: false,
            disable_lightning_damage: false,
            disable_drowning_damage: false,
            disable_suffocation_damage: false,
            disable_contact_damage: false,
            teleport_on_suffocation: false,
            disable_void_damage: false,
            teleport_on_void: false,
            safe_fall_on_void: false,
            disable_explosion_damage: false,
            disable_mob_damage: false,
            disable_death_messages: false,
            sign_chest_protection: false,
            disable_sign_chest_protection_check: true,
            disable_creature_crop_trampling: false,
            disable_player_crop_trampling: false,
            disable_creature_turtle_egg_trampling: false,
            disable_player_turtle_egg_trampling: false,
            disable_creature_sniffer_egg_trampling: false,
            disable_player_sniffer_egg_trampling: false,
            disallowed_lightning_blocks: BTreeSet::new(),
            prevent_lightning_fire: false,
            disable_thunder: false,
            disable_weather: false,
            disable_pig_zap: false,
            disable_villager_zap: false,
            disable_creeper_power: false,
            always_raining: false,
            always_thundering: false,
            disable_mushroom_spread: false,
            disable_ice_melting: false,
            disable_snow_melting: false,
            disable_snow_formation: false,
            disable_ice_formation: false,
            disable_leaf_decay: false,
            disable_grass_growth: false,
            disable_mycelium_spread: false,
            disable_vine_growth: false,
            disable_rock_growth: false,
            disable_sculk_growth: false,
            disable_crop_growth: false,
            disable_soil_dehydration: false,
            disable_soil_moisture_change: false,
            disable_coral_block_fade: false,
            disable_copper_block_fade: false,
            disable_lava_harden: false,
            allowed_snow_fall_over: BTreeSet::new(),
        }
    }
}

impl WorldConfig {
    /// A setting by upstream key, if the key exists.
    pub fn get(&self, key: &str) -> Option<Setting> {
        Some(match key {
            "summary-on-start" => Setting::Bool(self.summary_on_start),
            "op-permissions" => Setting::Bool(self.op_permissions),
            "build-permission-nodes.enable" => Setting::Bool(self.build_permissions),
            "build-permission-nodes.deny-message" => {
                Setting::Text(self.build_permission_deny_message.clone())
            }
            "event-handling.interaction-whitelist" => {
                Setting::Set(self.interaction_whitelist.clone())
            }
            "event-handling.emit-block-use-at-feet" => {
                Setting::Set(self.emit_block_use_at_feet.clone())
            }
            "event-handling.block-entity-spawns-with-untraceable-cause" => {
                Setting::Bool(self.strict_entity_spawn)
            }
            "event-handling.ignore-hopper-item-move-events" => {
                Setting::Bool(self.ignore_hopper_move_events)
            }
            "event-handling.break-hoppers-on-denied-move" => {
                Setting::Bool(self.break_denied_hoppers)
            }
            "regions.use-paper-entity-origin" => Setting::Bool(self.use_paper_entity_origin),
            "regions.enable" => Setting::Bool(self.use_regions),
            "regions.invincibility-removes-mobs" => {
                Setting::Bool(self.region_invincibility_removes_mobs)
            }
            "regions.cancel-chat-without-recipients" => {
                Setting::Bool(self.region_cancel_empty_chat_events)
            }
            "regions.nether-portal-protection" => {
                Setting::Bool(self.region_nether_portal_protection)
            }
            "regions.titles-always-use-default-times" => {
                Setting::Bool(self.force_default_title_times)
            }
            "regions.fake-player-build-override" => Setting::Bool(self.fake_player_build_override),
            "regions.explosion-flags-block-entity-damage" => {
                Setting::Bool(self.explosion_flag_cancellation)
            }
            "regions.high-frequency-flags" => Setting::Bool(self.high_freq_flags),
            "regions.protect-against-liquid-flow" => Setting::Bool(self.check_liquid_flow),
            "regions.wand" => Setting::Text(self.region_wand.clone()),
            "regions.max-claim-volume" => Setting::Int(self.max_claim_volume),
            "regions.claim-only-inside-existing-regions" => {
                Setting::Bool(self.claim_only_inside_existing_regions)
            }
            "regions.set-parent-on-claim" => Setting::Text(self.set_parent_on_claim.clone()),
            "regions.location-flags-only-inside-regions" => {
                Setting::Bool(self.bounded_location_flags)
            }
            "regions.max-region-count-per-player.default" => {
                Setting::Int(self.max_region_count_per_player)
            }
            "protection.item-durability" => Setting::Bool(self.item_durability),
            "protection.remove-infinite-stacks" => Setting::Bool(self.remove_infinite_stacks),
            "protection.disable-xp-orb-drops" => Setting::Bool(self.disable_exp_drops),
            "protection.use-max-priority-association" => {
                Setting::Bool(self.use_max_priority_association)
            }
            "gameplay.block-potions" => Setting::Set(self.block_potions.clone()),
            "gameplay.block-potions-overly-reliably" => Setting::Bool(self.block_potions_always),
            "gameplay.disable-conduit-effects" => Setting::Bool(self.disable_conduit_effects),
            "simulation.sponge.enable" => Setting::Bool(self.simulate_sponge),
            "simulation.sponge.radius" => Setting::Int(self.sponge_radius),
            "simulation.sponge.redstone" => Setting::Bool(self.redstone_sponges),
            "default.pumpkin-scuba" => Setting::Bool(self.pumpkin_scuba),
            "default.disable-health-regain" => Setting::Bool(self.disable_health_regain),
            "physics.no-physics-gravel" => Setting::Bool(self.no_physics_gravel),
            "physics.no-physics-sand" => Setting::Bool(self.no_physics_sand),
            "physics.vine-like-rope-ladders" => Setting::Bool(self.rope_ladders),
            "physics.allow-portal-anywhere" => Setting::Bool(self.allow_portal_anywhere),
            "physics.disable-water-damage-blocks" => {
                Setting::Set(self.prevent_water_damage.clone())
            }
            "ignition.block-tnt" => Setting::Bool(self.block_tnt_explosions),
            "ignition.block-tnt-block-damage" => Setting::Bool(self.block_tnt_block_damage),
            "ignition.block-lighter" => Setting::Bool(self.block_lighter),
            "fire.disable-lava-fire-spread" => Setting::Bool(self.prevent_lava_fire),
            "fire.disable-all-fire-spread" => Setting::Bool(self.disable_fire_spread),
            "fire.disable-fire-spread-blocks" => {
                Setting::Set(self.disable_fire_spread_blocks.clone())
            }
            "fire.lava-spread-blocks" => Setting::Set(self.allowed_lava_spread_over.clone()),
            "mobs.block-creeper-explosions" => Setting::Bool(self.block_creeper_explosions),
            "mobs.block-creeper-block-damage" => Setting::Bool(self.block_creeper_block_damage),
            "mobs.block-wither-explosions" => Setting::Bool(self.block_wither_explosions),
            "mobs.block-wither-block-damage" => Setting::Bool(self.block_wither_block_damage),
            "mobs.block-wither-skull-explosions" => {
                Setting::Bool(self.block_wither_skull_explosions)
            }
            "mobs.block-wither-skull-block-damage" => {
                Setting::Bool(self.block_wither_skull_block_damage)
            }
            "mobs.block-enderdragon-block-damage" => {
                Setting::Bool(self.block_ender_dragon_block_damage)
            }
            "mobs.block-enderdragon-portal-creation" => {
                Setting::Bool(self.block_ender_dragon_portal_creation)
            }
            "mobs.block-fireball-explosions" => Setting::Bool(self.block_fireball_explosions),
            "mobs.block-fireball-block-damage" => Setting::Bool(self.block_fireball_block_damage),
            "mobs.block-windcharge-explosions" => Setting::Bool(self.block_wind_charge_explosions),
            "mobs.anti-wolf-dumbness" => Setting::Bool(self.anti_wolf_dumbness),
            "mobs.allow-tamed-spawns" => Setting::Bool(self.allow_tamed_spawns),
            "mobs.disable-enderman-griefing" => Setting::Bool(self.disable_enderman_griefing),
            "mobs.disable-snowman-trails" => Setting::Bool(self.disable_snowman_trails),
            "mobs.block-painting-destroy" => Setting::Bool(self.block_entity_painting_destroy),
            "mobs.block-item-frame-destroy" => Setting::Bool(self.block_entity_item_frame_destroy),
            "mobs.block-armor-stand-destroy" => {
                Setting::Bool(self.block_entity_armor_stand_destroy)
            }
            "mobs.block-plugin-spawning" => Setting::Bool(self.block_plugin_spawning),
            "mobs.block-above-ground-slimes" => Setting::Bool(self.block_ground_slimes),
            "mobs.block-other-explosions" => Setting::Bool(self.block_other_explosions),
            "mobs.block-zombie-door-destruction" => {
                Setting::Bool(self.block_zombie_door_destruction)
            }
            "mobs.block-vehicle-entry" => Setting::Bool(self.block_entity_vehicle_entry),
            "mobs.block-creature-spawn" => Setting::Set(self.block_creature_spawn.clone()),
            "player-damage.disable-fall-damage" => Setting::Bool(self.disable_fall_damage),
            "player-damage.disable-lava-damage" => Setting::Bool(self.disable_lava_damage),
            "player-damage.disable-fire-damage" => Setting::Bool(self.disable_fire_damage),
            "player-damage.disable-lightning-damage" => {
                Setting::Bool(self.disable_lightning_damage)
            }
            "player-damage.disable-drowning-damage" => Setting::Bool(self.disable_drowning_damage),
            "player-damage.disable-suffocation-damage" => {
                Setting::Bool(self.disable_suffocation_damage)
            }
            "player-damage.disable-contact-damage" => Setting::Bool(self.disable_contact_damage),
            "player-damage.teleport-on-suffocation" => Setting::Bool(self.teleport_on_suffocation),
            "player-damage.disable-void-damage" => Setting::Bool(self.disable_void_damage),
            "player-damage.teleport-on-void-falling" => Setting::Bool(self.teleport_on_void),
            "player-damage.reset-fall-on-void-teleport" => Setting::Bool(self.safe_fall_on_void),
            "player-damage.disable-explosion-damage" => {
                Setting::Bool(self.disable_explosion_damage)
            }
            "player-damage.disable-mob-damage" => Setting::Bool(self.disable_mob_damage),
            "player-damage.disable-death-messages" => Setting::Bool(self.disable_death_messages),
            "chest-protection.enable" => Setting::Bool(self.sign_chest_protection),
            "chest-protection.disable-off-check" => {
                Setting::Bool(self.disable_sign_chest_protection_check)
            }
            "crops.disable-creature-trampling" => {
                Setting::Bool(self.disable_creature_crop_trampling)
            }
            "crops.disable-player-trampling" => Setting::Bool(self.disable_player_crop_trampling),
            "turtle-egg.disable-creature-trampling" => {
                Setting::Bool(self.disable_creature_turtle_egg_trampling)
            }
            "turtle-egg.disable-player-trampling" => {
                Setting::Bool(self.disable_player_turtle_egg_trampling)
            }
            "sniffer-egg.disable-creature-trampling" => {
                Setting::Bool(self.disable_creature_sniffer_egg_trampling)
            }
            "sniffer-egg.disable-player-trampling" => {
                Setting::Bool(self.disable_player_sniffer_egg_trampling)
            }
            "weather.prevent-lightning-strike-blocks" => {
                Setting::Set(self.disallowed_lightning_blocks.clone())
            }
            "weather.disable-lightning-strike-fire" => Setting::Bool(self.prevent_lightning_fire),
            "weather.disable-thunderstorm" => Setting::Bool(self.disable_thunder),
            "weather.disable-weather" => Setting::Bool(self.disable_weather),
            "weather.disable-pig-zombification" => Setting::Bool(self.disable_pig_zap),
            "weather.disable-villager-witchification" => Setting::Bool(self.disable_villager_zap),
            "weather.disable-powered-creepers" => Setting::Bool(self.disable_creeper_power),
            "weather.always-raining" => Setting::Bool(self.always_raining),
            "weather.always-thundering" => Setting::Bool(self.always_thundering),
            "dynamics.disable-mushroom-spread" => Setting::Bool(self.disable_mushroom_spread),
            "dynamics.disable-ice-melting" => Setting::Bool(self.disable_ice_melting),
            "dynamics.disable-snow-melting" => Setting::Bool(self.disable_snow_melting),
            "dynamics.disable-snow-formation" => Setting::Bool(self.disable_snow_formation),
            "dynamics.disable-ice-formation" => Setting::Bool(self.disable_ice_formation),
            "dynamics.disable-leaf-decay" => Setting::Bool(self.disable_leaf_decay),
            "dynamics.disable-grass-growth" => Setting::Bool(self.disable_grass_growth),
            "dynamics.disable-mycelium-spread" => Setting::Bool(self.disable_mycelium_spread),
            "dynamics.disable-vine-growth" => Setting::Bool(self.disable_vine_growth),
            "dynamics.disable-rock-growth" => Setting::Bool(self.disable_rock_growth),
            "dynamics.disable-sculk-growth" => Setting::Bool(self.disable_sculk_growth),
            "dynamics.disable-crop-growth" => Setting::Bool(self.disable_crop_growth),
            "dynamics.disable-soil-dehydration" => Setting::Bool(self.disable_soil_dehydration),
            "dynamics.disable-soil-moisture-change" => {
                Setting::Bool(self.disable_soil_moisture_change)
            }
            "dynamics.disable-coral-block-fade" => Setting::Bool(self.disable_coral_block_fade),
            "dynamics.disable-copper-block-fade" => Setting::Bool(self.disable_copper_block_fade),
            "dynamics.disable-lava-harden" => Setting::Bool(self.disable_lava_harden),
            "dynamics.snow-fall-blocks" => Setting::Set(self.allowed_snow_fall_over.clone()),
            _ => return None,
        })
    }

    /// Apply one typed override.
    pub fn apply(&mut self, key: &str, value: &Setting) -> Result<()> {
        let spec = key_spec(key).ok_or_else(|| unknown_key(key))?;
        if value.kind() != spec.kind {
            return Err(type_error(key, spec.kind, value));
        }
        match key {
            "summary-on-start" => self.summary_on_start = value.as_bool().expect("kind checked"),
            "op-permissions" => self.op_permissions = value.as_bool().expect("kind checked"),
            "build-permission-nodes.enable" => {
                self.build_permissions = value.as_bool().expect("kind checked")
            }
            "build-permission-nodes.deny-message" => {
                self.build_permission_deny_message =
                    value.as_text().expect("kind checked").to_owned()
            }
            "event-handling.interaction-whitelist" => {
                self.interaction_whitelist = value.as_set().expect("kind checked").clone()
            }
            "event-handling.emit-block-use-at-feet" => {
                self.emit_block_use_at_feet = value.as_set().expect("kind checked").clone()
            }
            "event-handling.block-entity-spawns-with-untraceable-cause" => {
                self.strict_entity_spawn = value.as_bool().expect("kind checked")
            }
            "event-handling.ignore-hopper-item-move-events" => {
                self.ignore_hopper_move_events = value.as_bool().expect("kind checked")
            }
            "event-handling.break-hoppers-on-denied-move" => {
                self.break_denied_hoppers = value.as_bool().expect("kind checked")
            }
            "regions.use-paper-entity-origin" => {
                self.use_paper_entity_origin = value.as_bool().expect("kind checked")
            }
            "regions.enable" => self.use_regions = value.as_bool().expect("kind checked"),
            "regions.invincibility-removes-mobs" => {
                self.region_invincibility_removes_mobs = value.as_bool().expect("kind checked")
            }
            "regions.cancel-chat-without-recipients" => {
                self.region_cancel_empty_chat_events = value.as_bool().expect("kind checked")
            }
            "regions.nether-portal-protection" => {
                self.region_nether_portal_protection = value.as_bool().expect("kind checked")
            }
            "regions.titles-always-use-default-times" => {
                self.force_default_title_times = value.as_bool().expect("kind checked")
            }
            "regions.fake-player-build-override" => {
                self.fake_player_build_override = value.as_bool().expect("kind checked")
            }
            "regions.explosion-flags-block-entity-damage" => {
                self.explosion_flag_cancellation = value.as_bool().expect("kind checked")
            }
            "regions.high-frequency-flags" => {
                self.high_freq_flags = value.as_bool().expect("kind checked")
            }
            "regions.protect-against-liquid-flow" => {
                self.check_liquid_flow = value.as_bool().expect("kind checked")
            }
            "regions.wand" => self.region_wand = value.as_text().expect("kind checked").to_owned(),
            "regions.max-claim-volume" => {
                self.max_claim_volume = value.as_int().expect("kind checked")
            }
            "regions.claim-only-inside-existing-regions" => {
                self.claim_only_inside_existing_regions = value.as_bool().expect("kind checked")
            }
            "regions.set-parent-on-claim" => {
                self.set_parent_on_claim = value.as_text().expect("kind checked").to_owned()
            }
            "regions.location-flags-only-inside-regions" => {
                self.bounded_location_flags = value.as_bool().expect("kind checked")
            }
            "regions.max-region-count-per-player.default" => {
                self.max_region_count_per_player = value.as_int().expect("kind checked")
            }
            "protection.item-durability" => {
                self.item_durability = value.as_bool().expect("kind checked")
            }
            "protection.remove-infinite-stacks" => {
                self.remove_infinite_stacks = value.as_bool().expect("kind checked")
            }
            "protection.disable-xp-orb-drops" => {
                self.disable_exp_drops = value.as_bool().expect("kind checked")
            }
            "protection.use-max-priority-association" => {
                self.use_max_priority_association = value.as_bool().expect("kind checked")
            }
            "gameplay.block-potions" => {
                self.block_potions = value.as_set().expect("kind checked").clone()
            }
            "gameplay.block-potions-overly-reliably" => {
                self.block_potions_always = value.as_bool().expect("kind checked")
            }
            "gameplay.disable-conduit-effects" => {
                self.disable_conduit_effects = value.as_bool().expect("kind checked")
            }
            "simulation.sponge.enable" => {
                self.simulate_sponge = value.as_bool().expect("kind checked")
            }
            "simulation.sponge.radius" => {
                self.sponge_radius = value.as_int().expect("kind checked")
            }
            "simulation.sponge.redstone" => {
                self.redstone_sponges = value.as_bool().expect("kind checked")
            }
            "default.pumpkin-scuba" => self.pumpkin_scuba = value.as_bool().expect("kind checked"),
            "default.disable-health-regain" => {
                self.disable_health_regain = value.as_bool().expect("kind checked")
            }
            "physics.no-physics-gravel" => {
                self.no_physics_gravel = value.as_bool().expect("kind checked")
            }
            "physics.no-physics-sand" => {
                self.no_physics_sand = value.as_bool().expect("kind checked")
            }
            "physics.vine-like-rope-ladders" => {
                self.rope_ladders = value.as_bool().expect("kind checked")
            }
            "physics.allow-portal-anywhere" => {
                self.allow_portal_anywhere = value.as_bool().expect("kind checked")
            }
            "physics.disable-water-damage-blocks" => {
                self.prevent_water_damage = value.as_set().expect("kind checked").clone()
            }
            "ignition.block-tnt" => {
                self.block_tnt_explosions = value.as_bool().expect("kind checked")
            }
            "ignition.block-tnt-block-damage" => {
                self.block_tnt_block_damage = value.as_bool().expect("kind checked")
            }
            "ignition.block-lighter" => self.block_lighter = value.as_bool().expect("kind checked"),
            "fire.disable-lava-fire-spread" => {
                self.prevent_lava_fire = value.as_bool().expect("kind checked")
            }
            "fire.disable-all-fire-spread" => {
                self.disable_fire_spread = value.as_bool().expect("kind checked")
            }
            "fire.disable-fire-spread-blocks" => {
                self.disable_fire_spread_blocks = value.as_set().expect("kind checked").clone()
            }
            "fire.lava-spread-blocks" => {
                self.allowed_lava_spread_over = value.as_set().expect("kind checked").clone()
            }
            "mobs.block-creeper-explosions" => {
                self.block_creeper_explosions = value.as_bool().expect("kind checked")
            }
            "mobs.block-creeper-block-damage" => {
                self.block_creeper_block_damage = value.as_bool().expect("kind checked")
            }
            "mobs.block-wither-explosions" => {
                self.block_wither_explosions = value.as_bool().expect("kind checked")
            }
            "mobs.block-wither-block-damage" => {
                self.block_wither_block_damage = value.as_bool().expect("kind checked")
            }
            "mobs.block-wither-skull-explosions" => {
                self.block_wither_skull_explosions = value.as_bool().expect("kind checked")
            }
            "mobs.block-wither-skull-block-damage" => {
                self.block_wither_skull_block_damage = value.as_bool().expect("kind checked")
            }
            "mobs.block-enderdragon-block-damage" => {
                self.block_ender_dragon_block_damage = value.as_bool().expect("kind checked")
            }
            "mobs.block-enderdragon-portal-creation" => {
                self.block_ender_dragon_portal_creation = value.as_bool().expect("kind checked")
            }
            "mobs.block-fireball-explosions" => {
                self.block_fireball_explosions = value.as_bool().expect("kind checked")
            }
            "mobs.block-fireball-block-damage" => {
                self.block_fireball_block_damage = value.as_bool().expect("kind checked")
            }
            "mobs.block-windcharge-explosions" => {
                self.block_wind_charge_explosions = value.as_bool().expect("kind checked")
            }
            "mobs.anti-wolf-dumbness" => {
                self.anti_wolf_dumbness = value.as_bool().expect("kind checked")
            }
            "mobs.allow-tamed-spawns" => {
                self.allow_tamed_spawns = value.as_bool().expect("kind checked")
            }
            "mobs.disable-enderman-griefing" => {
                self.disable_enderman_griefing = value.as_bool().expect("kind checked")
            }
            "mobs.disable-snowman-trails" => {
                self.disable_snowman_trails = value.as_bool().expect("kind checked")
            }
            "mobs.block-painting-destroy" => {
                self.block_entity_painting_destroy = value.as_bool().expect("kind checked")
            }
            "mobs.block-item-frame-destroy" => {
                self.block_entity_item_frame_destroy = value.as_bool().expect("kind checked")
            }
            "mobs.block-armor-stand-destroy" => {
                self.block_entity_armor_stand_destroy = value.as_bool().expect("kind checked")
            }
            "mobs.block-plugin-spawning" => {
                self.block_plugin_spawning = value.as_bool().expect("kind checked")
            }
            "mobs.block-above-ground-slimes" => {
                self.block_ground_slimes = value.as_bool().expect("kind checked")
            }
            "mobs.block-other-explosions" => {
                self.block_other_explosions = value.as_bool().expect("kind checked")
            }
            "mobs.block-zombie-door-destruction" => {
                self.block_zombie_door_destruction = value.as_bool().expect("kind checked")
            }
            "mobs.block-vehicle-entry" => {
                self.block_entity_vehicle_entry = value.as_bool().expect("kind checked")
            }
            "mobs.block-creature-spawn" => {
                self.block_creature_spawn = value.as_set().expect("kind checked").clone()
            }
            "player-damage.disable-fall-damage" => {
                self.disable_fall_damage = value.as_bool().expect("kind checked")
            }
            "player-damage.disable-lava-damage" => {
                self.disable_lava_damage = value.as_bool().expect("kind checked")
            }
            "player-damage.disable-fire-damage" => {
                self.disable_fire_damage = value.as_bool().expect("kind checked")
            }
            "player-damage.disable-lightning-damage" => {
                self.disable_lightning_damage = value.as_bool().expect("kind checked")
            }
            "player-damage.disable-drowning-damage" => {
                self.disable_drowning_damage = value.as_bool().expect("kind checked")
            }
            "player-damage.disable-suffocation-damage" => {
                self.disable_suffocation_damage = value.as_bool().expect("kind checked")
            }
            "player-damage.disable-contact-damage" => {
                self.disable_contact_damage = value.as_bool().expect("kind checked")
            }
            "player-damage.teleport-on-suffocation" => {
                self.teleport_on_suffocation = value.as_bool().expect("kind checked")
            }
            "player-damage.disable-void-damage" => {
                self.disable_void_damage = value.as_bool().expect("kind checked")
            }
            "player-damage.teleport-on-void-falling" => {
                self.teleport_on_void = value.as_bool().expect("kind checked")
            }
            "player-damage.reset-fall-on-void-teleport" => {
                self.safe_fall_on_void = value.as_bool().expect("kind checked")
            }
            "player-damage.disable-explosion-damage" => {
                self.disable_explosion_damage = value.as_bool().expect("kind checked")
            }
            "player-damage.disable-mob-damage" => {
                self.disable_mob_damage = value.as_bool().expect("kind checked")
            }
            "player-damage.disable-death-messages" => {
                self.disable_death_messages = value.as_bool().expect("kind checked")
            }
            "chest-protection.enable" => {
                self.sign_chest_protection = value.as_bool().expect("kind checked")
            }
            "chest-protection.disable-off-check" => {
                self.disable_sign_chest_protection_check = value.as_bool().expect("kind checked")
            }
            "crops.disable-creature-trampling" => {
                self.disable_creature_crop_trampling = value.as_bool().expect("kind checked")
            }
            "crops.disable-player-trampling" => {
                self.disable_player_crop_trampling = value.as_bool().expect("kind checked")
            }
            "turtle-egg.disable-creature-trampling" => {
                self.disable_creature_turtle_egg_trampling = value.as_bool().expect("kind checked")
            }
            "turtle-egg.disable-player-trampling" => {
                self.disable_player_turtle_egg_trampling = value.as_bool().expect("kind checked")
            }
            "sniffer-egg.disable-creature-trampling" => {
                self.disable_creature_sniffer_egg_trampling = value.as_bool().expect("kind checked")
            }
            "sniffer-egg.disable-player-trampling" => {
                self.disable_player_sniffer_egg_trampling = value.as_bool().expect("kind checked")
            }
            "weather.prevent-lightning-strike-blocks" => {
                self.disallowed_lightning_blocks = value.as_set().expect("kind checked").clone()
            }
            "weather.disable-lightning-strike-fire" => {
                self.prevent_lightning_fire = value.as_bool().expect("kind checked")
            }
            "weather.disable-thunderstorm" => {
                self.disable_thunder = value.as_bool().expect("kind checked")
            }
            "weather.disable-weather" => {
                self.disable_weather = value.as_bool().expect("kind checked")
            }
            "weather.disable-pig-zombification" => {
                self.disable_pig_zap = value.as_bool().expect("kind checked")
            }
            "weather.disable-villager-witchification" => {
                self.disable_villager_zap = value.as_bool().expect("kind checked")
            }
            "weather.disable-powered-creepers" => {
                self.disable_creeper_power = value.as_bool().expect("kind checked")
            }
            "weather.always-raining" => {
                self.always_raining = value.as_bool().expect("kind checked")
            }
            "weather.always-thundering" => {
                self.always_thundering = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-mushroom-spread" => {
                self.disable_mushroom_spread = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-ice-melting" => {
                self.disable_ice_melting = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-snow-melting" => {
                self.disable_snow_melting = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-snow-formation" => {
                self.disable_snow_formation = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-ice-formation" => {
                self.disable_ice_formation = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-leaf-decay" => {
                self.disable_leaf_decay = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-grass-growth" => {
                self.disable_grass_growth = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-mycelium-spread" => {
                self.disable_mycelium_spread = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-vine-growth" => {
                self.disable_vine_growth = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-rock-growth" => {
                self.disable_rock_growth = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-sculk-growth" => {
                self.disable_sculk_growth = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-crop-growth" => {
                self.disable_crop_growth = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-soil-dehydration" => {
                self.disable_soil_dehydration = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-soil-moisture-change" => {
                self.disable_soil_moisture_change = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-coral-block-fade" => {
                self.disable_coral_block_fade = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-copper-block-fade" => {
                self.disable_copper_block_fade = value.as_bool().expect("kind checked")
            }
            "dynamics.disable-lava-harden" => {
                self.disable_lava_harden = value.as_bool().expect("kind checked")
            }
            "dynamics.snow-fall-blocks" => {
                self.allowed_snow_fall_over = value.as_set().expect("kind checked").clone()
            }
            _ => return Err(no_setter(key)),
        }
        Ok(())
    }

    /// This config with an override layer applied.
    pub fn with_overrides(&self, overrides: &ConfigOverrides) -> Result<Self> {
        let mut config = self.clone();
        for (key, value) in &overrides.values {
            config.apply(key, value)?;
        }
        Ok(config)
    }

    /// A boolean by key.
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.get(key)?.as_bool()
    }

    /// An integer by key.
    pub fn get_int(&self, key: &str) -> Option<i32> {
        self.get(key)?.as_int()
    }

    /// A string by key.
    pub fn get_string(&self, key: &str) -> Option<String> {
        self.get(key)?.as_text().map(str::to_owned)
    }

    /// A string set by key.
    pub fn get_set(&self, key: &str) -> Option<BTreeSet<String>> {
        self.get(key)?.as_set().cloned()
    }
}

/// The spec for an upstream key.
pub fn key_spec(key: &str) -> Option<&'static KeySpec> {
    KEYS.iter().find(|spec| spec.key == key)
}

/// A per-world override layer. Unset keys inherit the global config.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfigOverrides {
    values: BTreeMap<String, Setting>,
}

impl ConfigOverrides {
    /// An empty layer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set one key, validating that it exists and has the right type.
    pub fn set(&mut self, key: impl Into<String>, value: Setting) -> Result<()> {
        let key = key.into();
        let spec = key_spec(&key).ok_or_else(|| unknown_key(&key))?;
        if value.kind() != spec.kind {
            return Err(type_error(&key, spec.kind, &value));
        }
        self.values.insert(key, value);
        Ok(())
    }

    /// Parse and set one key from its textual form.
    pub fn set_str(&mut self, key: &str, input: &str) -> Result<()> {
        let value = parse_setting(key, input)?;
        self.set(key, value)
    }

    /// The raw override for a key, if this layer sets it.
    pub fn get(&self, key: &str) -> Option<&Setting> {
        self.values.get(key)
    }

    /// The number of keys this layer sets.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether this layer sets nothing.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// Every key this layer sets.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.values.keys().map(String::as_str)
    }

    /// Build the world config by layering this on top of `global`.
    pub fn resolve(&self, global: &WorldConfig) -> Result<WorldConfig> {
        global.with_overrides(self)
    }
}

/// Parse one key's textual value according to its declared type.
pub fn parse_setting(key: &str, input: &str) -> Result<Setting> {
    let spec = key_spec(key).ok_or_else(|| unknown_key(key))?;
    match spec.kind {
        SettingKind::Bool => match input.trim().to_ascii_lowercase().as_str() {
            "true" | "yes" | "on" | "1" => Ok(Setting::Bool(true)),
            "false" | "no" | "off" | "0" => Ok(Setting::Bool(false)),
            _ => Err(value_error(key, SettingKind::Bool, input)),
        },
        SettingKind::Int => input
            .trim()
            .parse::<i32>()
            .map(Setting::Int)
            .map_err(|_| value_error(key, SettingKind::Int, input)),
        SettingKind::Text => Ok(Setting::Text(input.to_owned())),
        SettingKind::Set => Ok(Setting::Set(
            input
                .split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(str::to_owned)
                .collect(),
        )),
    }
}

fn unknown_key(key: &str) -> Error {
    Error::Usage(format!("unknown configuration key '{key}'"))
}

fn no_setter(key: &str) -> Error {
    Error::Usage(format!(
        "configuration key '{key}' is declared but has no setter: key table and apply() are out of sync"
    ))
}

fn type_error(key: &str, expected: SettingKind, value: &Setting) -> Error {
    Error::Usage(format!(
        "configuration key '{key}' expects a {}, got a {}",
        expected.as_str(),
        value.kind().as_str()
    ))
}

fn value_error(key: &str, kind: SettingKind, input: &str) -> Error {
    Error::Usage(format!(
        "invalid value '{input}' for configuration key '{key}': expected a {}",
        kind.as_str()
    ))
}
