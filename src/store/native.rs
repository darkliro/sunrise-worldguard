//! The native region format.
//!
//! Owner: lane **W1-F**.
//!
//! A small versioned binary encoding: a four-byte magic, a version, then the
//! regions. It is intentionally hand-written instead of a serde format so a
//! future field addition fails with a readable version error rather than a
//! silent misparse, and so the crate needs no codec dependency.
//!
//! Layout (all integers little-endian):
//!
//! ```text
//! "WGNR" | u16 version | u32 region count | region*
//! ```
//!
//! A region is its id, shape tag and payload, priority, optional parent, flag
//! map, group map, and the two domains. Strings are `u32` length + UTF-8 bytes.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::flag::state::{FlagValue, Location, OrderedF64, RegionGroup, State};
use crate::geom::BlockPos;
use crate::ids::{RegionId, WorldId};
use crate::region::{Domains, Region, Shape};
use crate::store::RegionStore;

const MAGIC: &[u8; 4] = b"WGNR";
/// The format version written by [`encode`].
pub const VERSION: u16 = 1;

/// Encode regions into the native byte format.
pub fn encode(regions: &[Region]) -> Vec<u8> {
    let mut writer = Writer::default();
    writer.bytes.extend_from_slice(MAGIC);
    writer.u16(VERSION);
    writer.u32(regions.len() as u32);
    for region in regions {
        writer.region(region);
    }
    writer.bytes
}

/// Decode regions from the native byte format.
pub fn decode(bytes: &[u8]) -> Result<Vec<Region>> {
    let mut reader = Reader::new(bytes);
    if reader.take(4)? != MAGIC {
        return Err(Error::Storage("not a native region file".to_owned()));
    }
    let version = reader.u16()?;
    if version != VERSION {
        return Err(Error::Storage(format!(
            "unsupported native region version {version}, expected {VERSION}"
        )));
    }
    let count = reader.u32()? as usize;
    let mut regions = Vec::with_capacity(count.min(64 * 1024));
    for _ in 0..count {
        regions.push(reader.region()?);
    }
    if !reader.remaining().is_empty() {
        return Err(Error::Storage(
            "trailing bytes after the last region".to_owned(),
        ));
    }
    Ok(regions)
}

/// Write regions to a file, creating parent directories.
pub fn write(path: &Path, regions: &[Region]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| Error::Storage(format!("{}: {error}", parent.display())))?;
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, encode(regions))
        .map_err(|error| Error::Storage(format!("{}: {error}", temporary.display())))?;
    fs::rename(&temporary, path)
        .map_err(|error| Error::Storage(format!("{}: {error}", path.display())))
}

/// Read regions from a file. A missing file is an empty world.
pub fn read(path: &Path) -> Result<Vec<Region>> {
    match fs::read(path) {
        Ok(bytes) => decode(&bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(Error::Storage(format!("{}: {error}", path.display()))),
    }
}

/// One native file per world.
#[derive(Clone, Debug)]
pub struct NativeStore {
    root: PathBuf,
}

impl NativeStore {
    /// A store rooted at a directory.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The file this store uses for a world.
    pub fn path(&self, world: &WorldId) -> PathBuf {
        self.root
            .join(format!("{}.regions", world_file_stem(world)))
    }
}

impl RegionStore for NativeStore {
    fn name(&self) -> &str {
        "native"
    }

    fn load(&self, world: &WorldId) -> Result<Vec<Region>> {
        read(&self.path(world))
    }

    fn save(&self, world: &WorldId, regions: &[Region]) -> Result<()> {
        write(&self.path(world), regions)
    }
}

pub(crate) fn world_file_stem(world: &WorldId) -> String {
    let mut stem: String = world
        .as_str()
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if stem.is_empty() || stem == "." || stem == ".." {
        stem.insert(0, '_');
    }
    stem
}

#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    fn u16(&mut self, value: u16) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn i32(&mut self, value: i32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn i64(&mut self, value: i64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn u128(&mut self, value: u128) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn f32(&mut self, value: f32) {
        self.bytes.extend_from_slice(&value.to_bits().to_le_bytes());
    }

    fn f64(&mut self, value: f64) {
        self.bytes.extend_from_slice(&value.to_bits().to_le_bytes());
    }

    fn string(&mut self, value: &str) {
        self.u32(value.len() as u32);
        self.bytes.extend_from_slice(value.as_bytes());
    }

    fn region(&mut self, region: &Region) {
        self.string(region.id.as_str());
        self.shape(&region.shape);
        self.i32(region.priority);
        match &region.parent {
            Some(parent) => {
                self.u8(1);
                self.string(parent.as_str());
            }
            None => self.u8(0),
        }

        self.u32(region.flags.len() as u32);
        for (name, value) in &region.flags {
            self.string(name);
            self.flag_value(value);
        }

        self.u32(region.groups.len() as u32);
        for (name, group) in &region.groups {
            self.string(name);
            self.u8(match group {
                RegionGroup::Members => 0,
                RegionGroup::Owners => 1,
                RegionGroup::NonMembers => 2,
                RegionGroup::NonOwners => 3,
                RegionGroup::All => 4,
                RegionGroup::None => 5,
            });
        }

        self.domains(&region.owners);
        self.domains(&region.members);
    }

    fn shape(&mut self, shape: &Shape) {
        match shape {
            Shape::Cuboid { min, max } => {
                self.u8(0);
                self.block_pos(*min);
                self.block_pos(*max);
            }
            Shape::Poly2d {
                points,
                min_y,
                max_y,
            } => {
                self.u8(1);
                self.u32(points.len() as u32);
                for point in points {
                    self.i32(point.x);
                    self.i32(point.y);
                }
                self.i32(*min_y);
                self.i32(*max_y);
            }
            Shape::Global => self.u8(2),
        }
    }

    fn block_pos(&mut self, pos: BlockPos) {
        self.i32(pos.x);
        self.i32(pos.y);
        self.i32(pos.z);
    }

    fn flag_value(&mut self, value: &FlagValue) {
        match value {
            FlagValue::State(state) => {
                self.u8(0);
                self.u8(u8::from(state.is_deny()));
            }
            FlagValue::Bool(value) => {
                self.u8(1);
                self.u8(u8::from(*value));
            }
            FlagValue::Int(value) => {
                self.u8(2);
                self.i64(*value);
            }
            FlagValue::Float(value) => {
                self.u8(3);
                self.f64(value.0);
            }
            FlagValue::Text(text) => {
                self.u8(4);
                self.string(text);
            }
            FlagValue::Set(values) => {
                self.u8(5);
                self.u32(values.len() as u32);
                for value in values {
                    self.flag_value(value);
                }
            }
            FlagValue::Location(location) => {
                self.u8(6);
                self.string(location.world.as_str());
                self.f64(location.x);
                self.f64(location.y);
                self.f64(location.z);
                self.f32(location.yaw);
                self.f32(location.pitch);
            }
            FlagValue::Vector(vector) => {
                self.u8(7);
                self.block_pos(*vector);
            }
            FlagValue::Registry(id) => {
                self.u8(8);
                self.string(id);
            }
        }
    }

    fn domains(&mut self, domains: &Domains) {
        self.u32(domains.players.len() as u32);
        for player in &domains.players {
            self.string(player);
        }
        self.u32(domains.unique_ids.len() as u32);
        for unique_id in &domains.unique_ids {
            self.u128(*unique_id);
        }
        self.u32(domains.groups.len() as u32);
        for group in &domains.groups {
            self.string(group);
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    fn remaining(&self) -> &'a [u8] {
        self.bytes
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        if self.bytes.len() < count {
            return Err(Error::Storage("truncated native region file".to_owned()));
        }
        let (head, tail) = self.bytes.split_at(count);
        self.bytes = tail;
        Ok(head)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(
            self.take(2)?.try_into().expect("2 bytes"),
        ))
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }

    fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }

    fn i64(&mut self) -> Result<i64> {
        Ok(i64::from_le_bytes(
            self.take(8)?.try_into().expect("8 bytes"),
        ))
    }

    fn u128(&mut self) -> Result<u128> {
        Ok(u128::from_le_bytes(
            self.take(16)?.try_into().expect("16 bytes"),
        ))
    }

    fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(u32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        )))
    }

    fn f64(&mut self) -> Result<f64> {
        Ok(f64::from_bits(u64::from_le_bytes(
            self.take(8)?.try_into().expect("8 bytes"),
        )))
    }

    fn string(&mut self) -> Result<String> {
        let length = self.u32()? as usize;
        let bytes = self.take(length)?;
        String::from_utf8(bytes.to_vec())
            .map_err(|_| Error::Storage("native region string is not UTF-8".to_owned()))
    }

    fn region(&mut self) -> Result<Region> {
        let id = RegionId::new(self.string()?)?;
        let shape = self.shape()?;
        let priority = self.i32()?;
        let parent = match self.u8()? {
            0 => None,
            _ => Some(RegionId::new(self.string()?)?),
        };

        let flag_count = self.u32()? as usize;
        let mut flags = BTreeMap::new();
        for _ in 0..flag_count {
            let name = self.string()?;
            flags.insert(name, self.flag_value()?);
        }

        let group_count = self.u32()? as usize;
        let mut groups = BTreeMap::new();
        for _ in 0..group_count {
            let name = self.string()?;
            let group = match self.u8()? {
                0 => RegionGroup::Members,
                1 => RegionGroup::Owners,
                2 => RegionGroup::NonMembers,
                3 => RegionGroup::NonOwners,
                4 => RegionGroup::All,
                5 => RegionGroup::None,
                _ => return Err(Error::Storage("unknown region group".to_owned())),
            };
            groups.insert(name, group);
        }

        Ok(Region {
            id,
            shape,
            priority,
            parent,
            flags,
            groups,
            owners: self.domains()?,
            members: self.domains()?,
        })
    }

    fn shape(&mut self) -> Result<Shape> {
        match self.u8()? {
            0 => {
                let min = self.block_pos()?;
                let max = self.block_pos()?;
                Ok(Shape::Cuboid { min, max })
            }
            1 => {
                let count = self.u32()? as usize;
                let mut points = Vec::with_capacity(count.min(64 * 1024));
                for _ in 0..count {
                    points.push(crate::geom::IVec2::new(self.i32()?, self.i32()?));
                }
                let min_y = self.i32()?;
                let max_y = self.i32()?;
                Ok(Shape::Poly2d {
                    points,
                    min_y,
                    max_y,
                })
            }
            2 => Ok(Shape::Global),
            _ => Err(Error::Storage("unknown shape tag".to_owned())),
        }
    }

    fn block_pos(&mut self) -> Result<BlockPos> {
        Ok(BlockPos::new(self.i32()?, self.i32()?, self.i32()?))
    }

    fn flag_value(&mut self) -> Result<FlagValue> {
        match self.u8()? {
            0 => Ok(FlagValue::State(if self.u8()? == 0 {
                State::Allow
            } else {
                State::Deny
            })),
            1 => Ok(FlagValue::Bool(self.u8()? != 0)),
            2 => Ok(FlagValue::Int(self.i64()?)),
            3 => Ok(FlagValue::Float(OrderedF64(self.f64()?))),
            4 => Ok(FlagValue::Text(self.string()?)),
            5 => {
                let count = self.u32()? as usize;
                let mut values = BTreeSet::new();
                for _ in 0..count {
                    values.insert(self.flag_value()?);
                }
                Ok(FlagValue::Set(values))
            }
            6 => Ok(FlagValue::Location(Location {
                world: WorldId::new(self.string()?),
                x: self.f64()?,
                y: self.f64()?,
                z: self.f64()?,
                yaw: self.f32()?,
                pitch: self.f32()?,
            })),
            7 => Ok(FlagValue::Vector(self.block_pos()?)),
            8 => Ok(FlagValue::Registry(self.string()?)),
            _ => Err(Error::Storage("unknown flag value tag".to_owned())),
        }
    }

    fn domains(&mut self) -> Result<Domains> {
        let mut domains = Domains::default();
        let count = self.u32()? as usize;
        for _ in 0..count {
            domains.players.insert(self.string()?);
        }
        let count = self.u32()? as usize;
        for _ in 0..count {
            domains.unique_ids.insert(self.u128()?);
        }
        let count = self.u32()? as usize;
        for _ in 0..count {
            domains.groups.insert(self.string()?);
        }
        Ok(domains)
    }
}
