//! Region persistence.
//!
//! Owner: **ARCH** for the trait; lane **W1-F** owns `native.rs` and `yaml.rs`,
//! lane **W5-A** owns `migrate.rs`.
//!
//! The store is per world, because upstream writes one `regions.yml` per world
//! directory and a region id is only unique inside its world.

pub mod migrate;
pub mod native;
pub mod yaml;

use crate::error::Result;
use crate::ids::WorldId;
use crate::region::Region;

/// A world's region store.
pub trait RegionStore {
    /// A human name for diagnostics, such as `file:/srv/world/regions.yml`.
    fn name(&self) -> &str;

    /// Load every region of a world.
    fn load(&self, world: &WorldId) -> Result<Vec<Region>>;

    /// Persist a world's regions, replacing whatever was there.
    fn save(&self, world: &WorldId, regions: &[Region]) -> Result<()>;
}
