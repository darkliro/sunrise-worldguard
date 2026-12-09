//! The flag registry and its per-class codecs.
//!
//! Owner: lane **W1-A**. See `PARITY_LEDGER.toml` (`kind = "flag"`).
//!
//! The registry has one entry per upstream flag (103 of them) and never
//! contains the companion `<flag>-group` entries: those are only reachable
//! through `-g`, exactly as upstream's `SimpleFlagRegistry` behaves.
//!
//! [`parse`] returns `None` for `none`, because upstream parses `none` as
//! "remove the flag" rather than as a value; the command layer must delete the
//! entry instead of storing a sentinel.

use std::collections::BTreeSet;

use crate::error::{Error, Result};
use crate::flag::RegionGroup;
use crate::flag::state::{FlagValue, Location, State};
use crate::geom::BlockPos;
use crate::ids::WorldId;

/// The class of a flag, with the ledger's exact type names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagType {
    /// A `StateFlag`: `allow` / `deny` / `none`.
    StateFlag,
    /// The `build` flag: state syntax plus membership semantics.
    BuildFlag,
    /// A `BooleanFlag`.
    BooleanFlag,
    /// A `StringFlag`.
    StringFlag,
    /// An `IntegerFlag`.
    IntegerFlag,
    /// A `DoubleFlag`.
    DoubleFlag,
    /// A `SetFlag` of text or registry ids.
    SetFlag(SetKind),
    /// A `LocationFlag`.
    LocationFlag,
    /// A `VectorFlag` (not currently used by a registry entry).
    VectorFlag,
    /// A `RegistryFlag`.
    RegistryFlag(RegistryKind),
}

impl FlagType {
    /// The ledger/upstream class name.
    pub fn as_str(self) -> &'static str {
        match self {
            FlagType::StateFlag => "StateFlag",
            FlagType::BuildFlag => "BuildFlag",
            FlagType::BooleanFlag => "BooleanFlag",
            FlagType::StringFlag => "StringFlag",
            FlagType::IntegerFlag => "IntegerFlag",
            FlagType::DoubleFlag => "DoubleFlag",
            FlagType::SetFlag(_) => "SetFlag",
            FlagType::LocationFlag => "LocationFlag",
            FlagType::VectorFlag => "VectorFlag",
            FlagType::RegistryFlag(_) => "RegistryFlag",
        }
    }
}

/// The element type of a `SetFlag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetKind {
    /// Free text, as `blocked-cmds` stores.
    Text,
    /// A registry id, as `deny-spawn` stores.
    Registry(RegistryKind),
}

/// Which registry a `RegistryFlag` value belongs to.
///
/// The crate stays game-free, so this only documents the family; the actual
/// membership check is supplied by the caller through [`ParseContext`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistryKind {
    /// `weather-lock`: a weather type.
    Weather,
    /// `game-mode`: a game mode.
    GameMode,
    /// `deny-spawn`: an entity type.
    EntityType,
}

/// Context a parser may need beyond the flag and the raw input.
///
/// `here` is the sender's location, used by `LocationFlag`/`VectorFlag`, and
/// `world` is the dimension for explicit coordinates. `registry` validates a
/// registry id against the live game registry; when absent, only the registry
/// id grammar is checked.
#[derive(Clone, Copy, Default)]
pub struct ParseContext<'a> {
    /// The sender's location, for `here`.
    pub here: Option<&'a Location>,
    /// The dimension explicit coordinates belong to.
    pub world: Option<&'a WorldId>,
    /// Whether a registry id exists in the live game registry.
    pub registry: Option<&'a dyn Fn(&str) -> bool>,
}

/// A flag registry entry.
pub struct FlagSpec {
    /// The registry name, with hyphens.
    pub name: &'static str,
    /// The flag class.
    pub kind: FlagType,
    /// The value used when a region has not set the flag; `None` is `null`.
    pub default: Option<FlagValue>,
    /// The default of the companion `<name>-group` flag.
    pub group_default: RegionGroup,
    /// The parser for this class.
    pub parser: ParseFn,
}

impl FlagSpec {
    /// The companion group flag's name.
    pub fn group_name(&self) -> String {
        format!("{}-group", self.name)
    }
}

/// A parser: the flag being parsed, the raw user input, and the context.
pub type ParseFn = fn(&FlagSpec, &str, &ParseContext<'_>) -> Result<Option<FlagValue>>;

static REGISTRY: [FlagSpec; 103] = [
    FlagSpec {
        name: "passthrough",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "nonplayer-protection-domains",
        kind: FlagType::SetFlag(SetKind::Text),
        default: None,
        group_default: RegionGroup::All,
        parser: parse_set,
    },
    FlagSpec {
        name: "build",
        kind: FlagType::BuildFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "block-break",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "block-place",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "use",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "interact",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "damage-animals",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "pvp",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "sleep",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "respawn-anchors",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "tnt",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "chest-access",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "vehicle-place",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "vehicle-destroy",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "lighter",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "ride",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "potion-splash",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "item-frame-rotation",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "block-trampling",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "firework-damage",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "use-anvil",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "use-dripleaf",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "wind-charge-burst",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "item-pickup",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "item-drop",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "exp-drops",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "mob-damage",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "creeper-explosion",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "enderdragon-block-damage",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "ghast-fireball",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "other-explosion",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "breeze-charge-explosion",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "wither-damage",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "enderman-grief",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "snowman-trails",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "ravager-grief",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "entity-painting-destroy",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "entity-item-frame-destroy",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "mob-spawning",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "deny-spawn",
        kind: FlagType::SetFlag(SetKind::Registry(RegistryKind::EntityType)),
        default: None,
        group_default: RegionGroup::All,
        parser: parse_set,
    },
    FlagSpec {
        name: "pistons",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "fire-spread",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "lava-fire",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "lightning",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "snow-fall",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "snow-melt",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "ice-form",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "ice-melt",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "frosted-ice-melt",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "frosted-ice-form",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "mushroom-growth",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "leaf-decay",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "grass-growth",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "mycelium-spread",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "vine-growth",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "rock-growth",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "sculk-growth",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "crop-growth",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "soil-dry",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "coral-fade",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "copper-fade",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "water-flow",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "lava-flow",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "moisture-change",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "lava-harden",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "weather-lock",
        kind: FlagType::RegistryFlag(RegistryKind::Weather),
        default: None,
        group_default: RegionGroup::All,
        parser: parse_registry,
    },
    FlagSpec {
        name: "time-lock",
        kind: FlagType::StringFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_string,
    },
    FlagSpec {
        name: "send-chat",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "receive-chat",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "blocked-cmds",
        kind: FlagType::SetFlag(SetKind::Text),
        default: None,
        group_default: RegionGroup::All,
        parser: parse_set,
    },
    FlagSpec {
        name: "allowed-cmds",
        kind: FlagType::SetFlag(SetKind::Text),
        default: None,
        group_default: RegionGroup::All,
        parser: parse_set,
    },
    FlagSpec {
        name: "teleport",
        kind: FlagType::LocationFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_location,
    },
    FlagSpec {
        name: "spawn",
        kind: FlagType::LocationFlag,
        default: None,
        group_default: RegionGroup::Members,
        parser: parse_location,
    },
    FlagSpec {
        name: "teleport-message",
        kind: FlagType::StringFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_string,
    },
    FlagSpec {
        name: "invincible",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Deny)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "fall-damage",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "natural-health-regen",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "natural-hunger-drain",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "entry",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::NonMembers,
        parser: parse_state,
    },
    FlagSpec {
        name: "exit",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::NonMembers,
        parser: parse_state,
    },
    FlagSpec {
        name: "exit-override",
        kind: FlagType::BooleanFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_boolean,
    },
    FlagSpec {
        name: "exit-via-teleport",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "enderpearl",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "chorus-fruit-teleport",
        kind: FlagType::StateFlag,
        default: Some(FlagValue::State(State::Allow)),
        group_default: RegionGroup::All,
        parser: parse_state,
    },
    FlagSpec {
        name: "greeting",
        kind: FlagType::StringFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_string,
    },
    FlagSpec {
        name: "farewell",
        kind: FlagType::StringFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_string,
    },
    FlagSpec {
        name: "greeting-title",
        kind: FlagType::StringFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_string,
    },
    FlagSpec {
        name: "farewell-title",
        kind: FlagType::StringFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_string,
    },
    FlagSpec {
        name: "notify-enter",
        kind: FlagType::BooleanFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_boolean,
    },
    FlagSpec {
        name: "notify-leave",
        kind: FlagType::BooleanFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_boolean,
    },
    FlagSpec {
        name: "game-mode",
        kind: FlagType::RegistryFlag(RegistryKind::GameMode),
        default: None,
        group_default: RegionGroup::All,
        parser: parse_registry,
    },
    FlagSpec {
        name: "heal-delay",
        kind: FlagType::IntegerFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_integer,
    },
    FlagSpec {
        name: "heal-amount",
        kind: FlagType::IntegerFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_integer,
    },
    FlagSpec {
        name: "heal-min-health",
        kind: FlagType::DoubleFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_double,
    },
    FlagSpec {
        name: "heal-max-health",
        kind: FlagType::DoubleFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_double,
    },
    FlagSpec {
        name: "feed-delay",
        kind: FlagType::IntegerFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_integer,
    },
    FlagSpec {
        name: "feed-amount",
        kind: FlagType::IntegerFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_integer,
    },
    FlagSpec {
        name: "feed-min-hunger",
        kind: FlagType::IntegerFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_integer,
    },
    FlagSpec {
        name: "feed-max-hunger",
        kind: FlagType::IntegerFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_integer,
    },
    FlagSpec {
        name: "deny-message",
        kind: FlagType::StringFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_string,
    },
    FlagSpec {
        name: "entry-deny-message",
        kind: FlagType::StringFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_string,
    },
    FlagSpec {
        name: "exit-deny-message",
        kind: FlagType::StringFlag,
        default: None,
        group_default: RegionGroup::All,
        parser: parse_string,
    },
];

/// Every registry entry, in ledger order.
pub fn all() -> &'static [FlagSpec] {
    &REGISTRY
}

/// The number of registry entries.
pub fn count() -> usize {
    REGISTRY.len()
}

/// Look a flag up by its exact name.
pub fn get(name: &str) -> Option<&'static FlagSpec> {
    REGISTRY.iter().find(|spec| spec.name == name)
}

/// Upstream's `fuzzyMatchFlag`: strip `-` from both sides and compare
/// case-insensitively, exact match only. There is no prefix matching.
pub fn fuzzy_match(name: &str) -> Option<&'static FlagSpec> {
    let wanted = normalise_name(name);
    REGISTRY
        .iter()
        .find(|spec| normalise_name(spec.name) == wanted)
}

fn normalise_name(name: &str) -> String {
    name.chars()
        .filter(|ch| *ch != '-')
        .map(|ch| ch.to_ascii_lowercase())
        .collect()
}

/// Parse a value with no context. `here` and a world are unavailable, so a
/// `LocationFlag`/`VectorFlag` that needs them fails.
pub fn parse(spec: &FlagSpec, input: &str) -> Result<Option<FlagValue>> {
    parse_with(spec, input, &ParseContext::default())
}

/// Parse a value with the caller's context.
pub fn parse_with(
    spec: &FlagSpec,
    input: &str,
    context: &ParseContext<'_>,
) -> Result<Option<FlagValue>> {
    (spec.parser)(spec, input, context)
}

/// Marshal a value back to the text a user typed, class by class.
pub fn marshal(value: &FlagValue) -> String {
    match value {
        FlagValue::Text(text) => text.replace('\n', "\\n"),
        other => other.to_string(),
    }
}

fn invalid(spec: &FlagSpec, input: &str, expected: &'static str) -> Error {
    Error::InvalidFlagValue {
        flag: spec.name.to_owned(),
        input: input.to_owned(),
        expected,
    }
}

pub(crate) fn parse_state(
    spec: &FlagSpec,
    input: &str,
    _context: &ParseContext<'_>,
) -> Result<Option<FlagValue>> {
    if input.trim().eq_ignore_ascii_case("allow") {
        Ok(Some(FlagValue::State(State::Allow)))
    } else if input.trim().eq_ignore_ascii_case("deny") {
        Ok(Some(FlagValue::State(State::Deny)))
    } else if input.trim().eq_ignore_ascii_case("none") {
        Ok(None)
    } else {
        Err(invalid(spec, input, "allow, deny, or none"))
    }
}

pub(crate) fn parse_boolean(
    spec: &FlagSpec,
    input: &str,
    _context: &ParseContext<'_>,
) -> Result<Option<FlagValue>> {
    let value = match input.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" | "1" => true,
        "false" | "no" | "off" | "0" => false,
        _ => {
            return Err(invalid(
                spec,
                input,
                "true, false, yes, no, on, off, 1, or 0",
            ));
        }
    };
    Ok(Some(FlagValue::Bool(value)))
}

pub(crate) fn parse_string(
    _spec: &FlagSpec,
    input: &str,
    _context: &ParseContext<'_>,
) -> Result<Option<FlagValue>> {
    Ok(Some(FlagValue::Text(input.replace("\\n", "\n"))))
}

pub(crate) fn parse_integer(
    spec: &FlagSpec,
    input: &str,
    _context: &ParseContext<'_>,
) -> Result<Option<FlagValue>> {
    input
        .trim()
        .parse::<i32>()
        .map(|value| Some(FlagValue::Int(value as i64)))
        .map_err(|_| invalid(spec, input, "an integer"))
}

pub(crate) fn parse_double(
    spec: &FlagSpec,
    input: &str,
    _context: &ParseContext<'_>,
) -> Result<Option<FlagValue>> {
    input
        .trim()
        .parse::<f64>()
        .map(|value| Some(FlagValue::float(value)))
        .map_err(|_| invalid(spec, input, "a number"))
}

pub(crate) fn parse_set(
    spec: &FlagSpec,
    input: &str,
    context: &ParseContext<'_>,
) -> Result<Option<FlagValue>> {
    let element = match spec.kind {
        FlagType::SetFlag(element) => element,
        _ => SetKind::Text,
    };
    let mut values = BTreeSet::new();
    for part in input
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        let value = match element {
            SetKind::Text => FlagValue::Text(part.to_owned()),
            SetKind::Registry(_) => parse_registry_value(spec, part, context)?,
        };
        values.insert(value);
    }
    Ok(Some(FlagValue::Set(values)))
}

pub(crate) fn parse_location(
    spec: &FlagSpec,
    input: &str,
    context: &ParseContext<'_>,
) -> Result<Option<FlagValue>> {
    if input.trim().eq_ignore_ascii_case("here") {
        return context
            .here
            .cloned()
            .map(|location| Some(FlagValue::Location(location)))
            .ok_or_else(|| invalid(spec, input, "here or x,y,z[,yaw,pitch]"));
    }

    let parts: Vec<&str> = input.split(',').map(str::trim).collect();
    if parts.len() != 3 && parts.len() != 5 {
        return Err(invalid(spec, input, "here or x,y,z[,yaw,pitch]"));
    }

    let coordinate = |text: &str| {
        text.parse::<f64>()
            .map_err(|_| invalid(spec, input, "here or x,y,z[,yaw,pitch]"))
    };
    let angle = |text: &str| {
        text.parse::<f32>()
            .map_err(|_| invalid(spec, input, "here or x,y,z[,yaw,pitch]"))
    };

    let x = coordinate(parts[0])?;
    let y = coordinate(parts[1])?;
    let z = coordinate(parts[2])?;
    let (yaw, pitch) = if parts.len() == 5 {
        (angle(parts[3])?, angle(parts[4])?)
    } else {
        (0.0, 0.0)
    };

    let world = context
        .here
        .map(|location| location.world.clone())
        .or_else(|| context.world.cloned())
        .ok_or_else(|| invalid(spec, input, "a world for the coordinates"))?;

    Ok(Some(FlagValue::Location(Location {
        world,
        x,
        y,
        z,
        yaw,
        pitch,
    })))
}

pub fn parse_vector(
    spec: &FlagSpec,
    input: &str,
    context: &ParseContext<'_>,
) -> Result<Option<FlagValue>> {
    if input.trim().eq_ignore_ascii_case("here") {
        return context
            .here
            .map(|location| FlagValue::Vector(location.block_pos()))
            .map(Some)
            .ok_or_else(|| invalid(spec, input, "here or x,y,z"));
    }

    let parts: Vec<&str> = input.split(',').map(str::trim).collect();
    if parts.len() != 3 {
        return Err(invalid(spec, input, "here or x,y,z"));
    }
    let component = |text: &str| {
        text.parse::<i32>()
            .map_err(|_| invalid(spec, input, "here or x,y,z"))
    };
    Ok(Some(FlagValue::Vector(BlockPos::new(
        component(parts[0])?,
        component(parts[1])?,
        component(parts[2])?,
    ))))
}

pub(crate) fn parse_registry(
    spec: &FlagSpec,
    input: &str,
    context: &ParseContext<'_>,
) -> Result<Option<FlagValue>> {
    Ok(Some(parse_registry_value(spec, input, context)?))
}

fn parse_registry_value(
    spec: &FlagSpec,
    input: &str,
    context: &ParseContext<'_>,
) -> Result<FlagValue> {
    let token = input.trim();
    let valid_grammar = !token.is_empty()
        && !token.contains(',')
        && token
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | ':' | '/'));
    if !valid_grammar {
        return Err(invalid(spec, input, "a registry id"));
    }
    if let Some(validate) = context.registry
        && !validate(token)
    {
        return Err(invalid(spec, input, "a registry id"));
    }
    Ok(FlagValue::Registry(token.to_ascii_lowercase()))
}
