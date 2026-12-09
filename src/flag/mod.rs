//! The flag registry and its codecs.
//!
//! Owner: lane **W1-A**. See `PARITY_LEDGER.toml` (`kind = "flag"`).
//!
//! [`parse`] holds the 103-entry registry, the per-class parsers and the
//! marshallers. [`state`] is the frozen value algebra every other lane uses.

pub mod parse;
pub mod state;

pub use parse::{
    FlagSpec, FlagType, ParseContext, RegistryKind, SetKind, all, count, fuzzy_match, get, marshal,
    parse, parse_vector, parse_with,
};
pub use state::{Association, FlagValue, Location, RegionGroup, State};
