//! The seam the game side implements.
//!
//! Owner: **ARCH** for the traits; lane **W4-D** owns `worldedit.rs`,
//! `permissions.rs` and `world.rs`.
//!
//! Two directions of dependency meet here:
//!
//! * `sunrise-worldedit` declares a `ProtectionCheck` trait
//!   (`src/world.rs:88` in that crate) with `can_edit` and `can_edit_region`.
//!   [`RegionProtection`] is the same shape, backed by this crate's engine, so
//!   the adapter in the game crate is a one-line delegation.
//! * the mod's hooks call [`RegionProtection`] to decide whether to cancel an
//!   action. That is the only place a bypass permission may be consulted.

pub mod permissions;
pub mod world;
pub mod worldedit;

use crate::geom::BlockPos;
use crate::ids::WorldId;

/// Whether a subject may change the world at a position.
///
/// Deliberately identical in shape to `sunrise-worldedit`'s trait so the game
/// adapter can implement one with the other without a conversion type.
pub trait ProtectionCheck {
    /// Whether `player` may modify the block at `pos` in `world`.
    fn can_edit(&self, player: &str, world: &WorldId, pos: BlockPos) -> bool;

    /// Whether `player` may modify every block in the box.
    ///
    /// The default checks the two corners; an implementation that can do better
    /// (a single region query over the box) should override it.
    fn can_edit_region(&self, player: &str, world: &WorldId, min: BlockPos, max: BlockPos) -> bool {
        self.can_edit(player, world, min) && self.can_edit(player, world, max)
    }
}

/// A protection check that allows everything.
#[derive(Clone, Copy, Debug, Default)]
pub struct AllowAll;

impl ProtectionCheck for AllowAll {
    fn can_edit(&self, _player: &str, _world: &WorldId, _pos: BlockPos) -> bool {
        true
    }
}

/// A protection check that refuses everything, used when region data failed to
/// load so a broken store cannot become an unguarded server.
#[derive(Clone, Copy, Debug, Default)]
pub struct DenyAll;

impl ProtectionCheck for DenyAll {
    fn can_edit(&self, _player: &str, _world: &WorldId, _pos: BlockPos) -> bool {
        false
    }
}

/// The engine-backed protection check.
///
/// W4-D wires this to a region manager and a permission subject. It is declared
/// here so the shape is visible to every lane that has to satisfy it.
pub struct RegionProtection;
