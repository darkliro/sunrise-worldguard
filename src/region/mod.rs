//! Regions: the unit that is stored, indexed and queried.
//!
//! Owner: **ARCH** for this file; lane **W1-B** owns `contains.rs` and
//! `overlap.rs`, which add the inherent methods on [`Region`] and [`Shape`].
//! Nothing here is allowed to be re-defined per lane: a second region type
//! would split the store, the index and the resolver at once.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::flag::FlagValue;
use crate::geom::{Aabb, BlockPos, IVec2};
use crate::ids::RegionId;

pub mod contains;
pub mod overlap;
pub mod shape;

pub use shape::Shape;

/// The storage name of a region type. These three strings are the upstream
/// `RegionType` names and appear verbatim in `regions.yml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RegionType {
    /// An axis-aligned box.
    Cuboid,
    /// An XZ polygon between two Y levels.
    #[serde(rename = "poly2d")]
    Poly2d,
    /// The region whose id is `__global__`.
    Global,
}

impl RegionType {
    /// The storage name.
    pub fn as_str(self) -> &'static str {
        match self {
            RegionType::Cuboid => "cuboid",
            RegionType::Poly2d => "poly2d",
            RegionType::Global => "global",
        }
    }

    /// Parse a storage name. Unknown names are an error, never a skip.
    pub fn parse(input: &str) -> Result<Self> {
        match input {
            "cuboid" => Ok(RegionType::Cuboid),
            "poly2d" => Ok(RegionType::Poly2d),
            "global" => Ok(RegionType::Global),
            other => Err(Error::UnknownRegionType(other.to_owned())),
        }
    }
}

impl std::fmt::Display for RegionType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The players, UUIDs and groups attached to a region as owners or members.
///
/// Upstream keeps these in one `DefaultDomain` with three sub-domains; the
/// three sets are the wire shape and the membership union is
/// `players ∪ names(uuids) ∪ members-of(groups)`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Domains {
    /// Player names, lowercased.
    pub players: BTreeSet<String>,
    /// Player UUIDs as 128-bit values.
    pub unique_ids: BTreeSet<u128>,
    /// Permission-group names.
    pub groups: BTreeSet<String>,
}

impl Domains {
    /// Whether nothing at all is attached.
    pub fn is_empty(&self) -> bool {
        self.players.is_empty() && self.unique_ids.is_empty() && self.groups.is_empty()
    }
}

/// One protected region.
///
/// The parent is stored by id rather than by reference: storage is a file, the
/// manager resolves ids, and both need the same representation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    /// The validated, normalised id.
    pub id: RegionId,
    /// The geometry.
    pub shape: Shape,
    /// Higher wins. Ignored (forced to the minimum) for the global region.
    pub priority: i32,
    /// The parent region, if any.
    pub parent: Option<RegionId>,
    /// Flag values keyed by flag name.
    pub flags: BTreeMap<String, FlagValue>,
    /// Region group values keyed by the companion flag name (`<flag>-group`).
    pub groups: BTreeMap<String, crate::flag::RegionGroup>,
    /// Owners.
    pub owners: Domains,
    /// Members.
    pub members: Domains,
}

impl Region {
    /// A region with no flags, no parent and no domains.
    pub fn new(id: RegionId, shape: Shape) -> Self {
        Self {
            id,
            shape,
            priority: 0,
            parent: None,
            flags: BTreeMap::new(),
            groups: BTreeMap::new(),
            owners: Domains::default(),
            members: Domains::default(),
        }
    }

    /// The `__global__` region, which holds flags but no area.
    pub fn global() -> Self {
        Self::new(
            RegionId::new(crate::ids::GLOBAL_REGION_ID)
                .expect("the global region id is a valid id"),
            Shape::global(),
        )
    }

    /// The region type.
    pub fn region_type(&self) -> RegionType {
        self.shape.kind()
    }

    /// Whether the region encloses area at all. The global region does not, and
    /// is excluded from every overlap query.
    pub fn is_physical(&self) -> bool {
        !matches!(self.shape, Shape::Global)
    }

    /// The bounding box, if the region has one.
    pub fn bounds(&self) -> Option<Aabb> {
        self.shape.bounds()
    }

    /// The number of blocks, with upstream's saturation and quirks.
    pub fn volume(&self) -> u64 {
        self.shape.volume()
    }

    /// The effective priority used by resolution: the global region is forced
    /// below everything, whatever it stores.
    pub fn effective_priority(&self) -> i32 {
        if self.id.is_global() {
            i32::MIN
        } else {
            self.priority
        }
    }

    /// The flag value exactly as stored on this region, without inheritance or
    /// region-group filtering.
    pub fn flag(&self, name: &str) -> Option<&FlagValue> {
        self.flags.get(name)
    }

    /// The region-group override stored with this region for a flag, if any.
    pub fn group(&self, flag_name: &str) -> Option<crate::flag::RegionGroup> {
        self.groups.get(&group_flag_name(flag_name)).copied()
    }
}

/// The name of the companion group flag for a flag.
pub fn group_flag_name(flag_name: &str) -> String {
    format!("{flag_name}-group")
}

/// A polygon needs at least three points and a non-inverted Y range.
pub fn validate_polygon(points: &[IVec2], min_y: i32, max_y: i32) -> Result<()> {
    if points.len() < 3 {
        return Err(Error::Usage(format!(
            "A poly2d region needs at least 3 points, got {}",
            points.len()
        )));
    }
    if min_y > max_y {
        return Err(Error::Usage(format!(
            "A poly2d region needs min-y <= max-y, got {min_y} > {max_y}"
        )));
    }
    Ok(())
}

/// The Y level used by `/rg teleport -c` and by the spawn point of a region.
pub fn center_y(region: &Region) -> i32 {
    match region.bounds() {
        Some(bounds) => bounds.min.y + (bounds.max.y - bounds.min.y) / 2,
        None => 0,
    }
}

/// A block position inside the region, used by teleport and debug commands.
pub fn anchor(region: &Region) -> Option<BlockPos> {
    let bounds = region.bounds()?;
    Some(BlockPos::new(
        bounds.min.x + (bounds.max.x - bounds.min.x) / 2,
        center_y(region),
        bounds.min.z + (bounds.max.z - bounds.min.z) / 2,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cuboid(id: &str, min: BlockPos, max: BlockPos) -> Region {
        Region::new(RegionId::new(id).unwrap(), Shape::cuboid(min, max))
    }

    #[test]
    fn global_is_never_physical_and_has_minimum_priority() {
        let mut global = Region::global();
        global.priority = 1000;
        assert!(!global.is_physical());
        assert_eq!(global.effective_priority(), i32::MIN);
        assert!(global.bounds().is_none());
        assert_eq!(global.volume(), 0);
    }

    #[test]
    fn normal_regions_keep_their_priority() {
        let mut region = cuboid("a", BlockPos::ZERO, BlockPos::ONE);
        region.priority = -3;
        assert_eq!(region.effective_priority(), -3);
        assert!(region.is_physical());
    }

    #[test]
    fn group_flag_names_are_suffixed() {
        assert_eq!(group_flag_name("build"), "build-group");
        let mut region = cuboid("a", BlockPos::ZERO, BlockPos::ONE);
        region
            .groups
            .insert(group_flag_name("build"), crate::flag::RegionGroup::Members);
        assert_eq!(
            region.group("build"),
            Some(crate::flag::RegionGroup::Members)
        );
        assert_eq!(region.group("pvp"), None);
    }

    #[test]
    fn region_type_names_are_the_storage_names() {
        for (region_type, name) in [
            (RegionType::Cuboid, "cuboid"),
            (RegionType::Poly2d, "poly2d"),
            (RegionType::Global, "global"),
        ] {
            assert_eq!(region_type.as_str(), name);
            assert_eq!(RegionType::parse(name).unwrap(), region_type);
        }
        assert!(RegionType::parse("sphere").is_err());
    }

    #[test]
    fn anchor_is_inside_the_box() {
        let region = cuboid("a", BlockPos::new(0, 10, 0), BlockPos::new(2, 14, 4));
        assert_eq!(anchor(&region), Some(BlockPos::new(1, 12, 2)));
    }

    #[test]
    fn polygon_validation_rejects_degenerate_shapes() {
        let two = [IVec2::ZERO, IVec2::ONE];
        assert!(validate_polygon(&two, 0, 10).is_err());
        let three = [IVec2::ZERO, IVec2::ONE, IVec2::new(0, 1)];
        assert!(validate_polygon(&three, 10, 0).is_err());
        assert!(validate_polygon(&three, 0, 10).is_ok());
    }
}
