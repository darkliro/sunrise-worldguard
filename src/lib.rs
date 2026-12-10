//! A WorldGuard-parity region engine for Sunrise.
//!
//! This crate is the engine half of WorldGuard: regions, flags, resolution,
//! queries, sessions and the command surface, with no game types in it. The
//! adapter half lives with the mod and talks to this crate through
//! [`adapter::ProtectionCheck`] and [`adapter::RegionProtection`].
//!
//! Parity is measured against `PARITY_LEDGER.toml`; see `PARITY_AUDIT.md` for
//! the upstream behaviour and `MASTERPLAN.md` for the lane that owns each file.
//! Do not add a module here without adding its owner to the masterplan: the
//! lane boundaries are what let the work run in parallel.

#![forbid(unsafe_code)]

pub mod adapter;
pub mod blacklist;
pub mod chest;
pub mod command;
pub mod config;
pub mod domain;
pub mod error;
pub mod flag;
pub mod geom;
pub mod ids;
pub mod index;
pub mod manager;
pub mod order;
pub mod permission;
pub mod protection;
pub mod query;
pub mod query_impl;
pub mod region;
pub mod resolve;
pub mod sdk_plugin;
pub mod session;
pub mod store;

pub use adapter::{AllowAll, ProtectionCheck, RegionProtection};
pub use error::{Error, Result};
pub use flag::state::{Association, FlagValue, Location, RegionGroup, State};
pub use geom::{Aabb, BlockPos, IVec2, chunk_of};
pub use ids::{RegionId, WorldId};
pub use query::ApplicableRegionSet;
pub use region::{Domains, Region, Shape};
pub use sdk_plugin::WorldGuardPlugin;
