//! Per-player sessions and their handlers.
//!
//! Owner: lane **W2-D** (this file and its two submodules).
//!
//! A session is the per-player state that the flag handlers keep between ticks:
//! which regions the player was in, which messages have already been sent, and
//! how long until the next heal or feed. It is deliberately separate from the
//! query engine: queries are stateless, sessions are not.

pub mod engine;
pub mod handler;

pub use engine::{
    BYPASS_CACHE_LIFETIME, Clock, GameMode, HandlerFactory, Player, Position, RUN_DELAY,
    RegionSource, SESSION_LIFETIME, Session, SessionManager, SystemClock, Weather,
};
pub use handler::Handler;

/// How a player arrived at a position, which decides whether entry can be
/// cancelled and whether exit-suppression applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveType {
    /// A respawn.
    Respawn,
    /// Boarding a vehicle.
    Embark,
    /// Ordinary walking.
    Move,
    /// Gliding with an elytra.
    Glide,
    /// Swimming.
    Swim,
    /// A teleport of any kind.
    Teleport,
    /// Riding a vehicle.
    Ride,
    /// Movement that cannot be cancelled.
    OtherNonCancellable,
    /// Movement that can be cancelled.
    OtherCancellable,
}

impl MoveType {
    /// Whether a refused entry can stop this movement.
    pub fn is_cancellable(self) -> bool {
        matches!(
            self,
            MoveType::Embark
                | MoveType::Move
                | MoveType::Glide
                | MoveType::Swim
                | MoveType::Teleport
                | MoveType::Ride
                | MoveType::OtherCancellable
        )
    }

    /// Whether this movement is a teleport, which decides whether
    /// `exit-via-teleport` applies.
    pub fn is_teleport(self) -> bool {
        matches!(self, MoveType::Respawn | MoveType::Teleport)
    }
}
