//! The flag registry and its codecs.
//!
//! Owner: lane **W1-A**. This module currently declares nothing but its
//! submodules so the crate compiles; the 103 registrations and the per-class
//! parsers land in that lane. See `PARITY_LEDGER.toml` (`kind = "flag"`).

pub mod parse;
pub mod state;

pub use state::{Association, FlagValue, Location, RegionGroup, State};
