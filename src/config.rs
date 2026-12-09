//! World-level configuration.
//!
//! Owner: lane **W1-E** from Wave 1 (seeded here so the crate compiles).
//!
//! Upstream declares 122 world-level settings
//! (`WorldConfiguration.java:51-186`) and inherits unset values from the global
//! config. The struct below carries only the settings that resolution and
//! commands need in order to compile; W1-E expands it to the full set, one field
//! per upstream key, with upstream defaults.

use std::collections::BTreeSet;

/// The settings that apply to one world.
#[derive(Clone, Debug)]
pub struct WorldConfig {
    /// Whether region protection runs at all in this world.
    pub use_regions: bool,
    /// Whether high-frequency flags are evaluated on every event.
    pub high_freq_flags: bool,
    /// Whether location flags are clamped to their region.
    pub bounded_location_flags: bool,
    /// Whether an applicable set's association is taken from the highest
    /// priority region only.
    pub use_max_priority_association: bool,
    /// The largest volume a player may claim without the unlimited node.
    pub max_claim_volume: u64,
    /// The default number of regions a player may own.
    pub max_region_count_per_player: u32,
    /// Whether a claim must sit inside a region the player already owns.
    pub claim_only_inside_existing_regions: bool,
    /// A template region new claims inherit flags and members from.
    pub set_parent_on_claim: Option<String>,
    /// Whether `worldguard.build.block.<material>` nodes are enforced.
    pub build_permissions: bool,
    /// The message printed when a build permission node is missing.
    pub build_permission_deny_message: String,
    /// Whether liquid flow is subject to region flags.
    pub check_liquid_flow: bool,
    /// Whether region entry/exit messages are suppressed while the player is
    /// bypassing.
    pub announce_bypass_status: bool,
    /// Creature types that never spawn, regardless of flags.
    pub block_creature_spawn: BTreeSet<String>,
}

impl Default for WorldConfig {
    fn default() -> Self {
        Self {
            use_regions: true,
            high_freq_flags: false,
            bounded_location_flags: true,
            use_max_priority_association: false,
            max_claim_volume: 100_000,
            max_region_count_per_player: 7,
            claim_only_inside_existing_regions: false,
            set_parent_on_claim: None,
            build_permissions: false,
            build_permission_deny_message: String::new(),
            check_liquid_flow: false,
            announce_bypass_status: true,
            block_creature_spawn: BTreeSet::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_upstream() {
        let config = WorldConfig::default();
        assert!(config.use_regions);
        assert_eq!(config.max_region_count_per_player, 7);
        assert_eq!(config.max_claim_volume, 100_000);
        assert!(!config.claim_only_inside_existing_regions);
        assert!(!config.build_permissions);
    }
}
