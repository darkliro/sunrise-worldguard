//! The `regions.yml` importer and exporter.
//!
//! Owner: lane **W1-F**.
//!
//! Upstream's live format is a YAML document whose `regions` map holds one
//! entry per region. The crate has no YAML dependency, so this module parses
//! and writes the subset `YamlRegionFile` produces: block mappings, flow
//! mappings and sequences, and plain or quoted scalars. That subset is exactly
//! what an existing `regions.yml` contains, and it round-trips.
//!
//! Unknown keys are kept: [`YamlDocument`] records the root keys and per-region
//! keys this crate does not model, and [`YamlDocument::export`] writes them back
//! so a migration does not drop data. The [`RegionStore`] wrapper cannot carry
//! them, because its `save` takes only regions; use the document API when the
//! extra keys matter.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::flag::state::{FlagValue, Location, RegionGroup, State};
use crate::geom::{BlockPos, IVec2};
use crate::ids::{RegionId, WorldId};
use crate::region::{Domains, Region, RegionType, Shape};
use crate::store::RegionStore;
use crate::store::native::world_file_stem;

/// A parsed YAML value.
#[derive(Clone, Debug, PartialEq)]
pub enum YamlValue {
    /// `null`, `~`, or an empty value.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// An integer.
    Int(i64),
    /// A floating point number.
    Float(f64),
    /// Text.
    Text(String),
    /// A sequence.
    List(Vec<YamlValue>),
    /// A mapping.
    Map(BTreeMap<String, YamlValue>),
}

impl YamlValue {
    /// This value as a mapping.
    pub fn as_map(&self) -> Option<&BTreeMap<String, YamlValue>> {
        match self {
            YamlValue::Map(map) => Some(map),
            _ => None,
        }
    }

    /// This value as a sequence.
    pub fn as_list(&self) -> Option<&[YamlValue]> {
        match self {
            YamlValue::List(values) => Some(values),
            _ => None,
        }
    }

    /// This value as text.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            YamlValue::Text(text) => Some(text),
            _ => None,
        }
    }

    /// This value as a boolean.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            YamlValue::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// This value as an integer.
    pub fn as_int(&self) -> Option<i64> {
        match self {
            YamlValue::Int(value) => Some(*value),
            _ => None,
        }
    }

    /// This value as a number.
    pub fn as_number(&self) -> Option<f64> {
        match self {
            YamlValue::Int(value) => Some(*value as f64),
            YamlValue::Float(value) => Some(*value),
            _ => None,
        }
    }
}

/// The flag class a [`crate::flags`] name resolves to, as far as YAML typing
/// needs to know. The registry is owned by W1-A; pass its lookup to
/// [`import_with`] when the key name alone is not enough.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagKind {
    /// `allow` / `deny`.
    State,
    /// `true` / `false`.
    Bool,
    /// An integer.
    Int,
    /// A floating point number.
    Float,
    /// Free text.
    Text,
    /// A sequence of sub-values.
    Set,
    /// A world-aware position.
    Location,
    /// An integer vector.
    Vector,
    /// A namespaced registry id.
    Registry,
}

/// An imported `regions.yml`, with the keys this crate does not model.
#[derive(Clone, Debug, Default)]
pub struct YamlDocument {
    /// The regions, in file order.
    pub regions: Vec<Region>,
    /// Root keys other than `regions`.
    pub unknown_root: BTreeMap<String, YamlValue>,
    /// Per-region keys this crate does not model.
    pub unknown_regions: BTreeMap<RegionId, BTreeMap<String, YamlValue>>,
}

impl YamlDocument {
    /// Serialise back to YAML, including unknown keys.
    pub fn export(&self) -> String {
        let mut root = self.unknown_root.clone();
        let mut regions = BTreeMap::new();
        for region in &self.regions {
            let mut map = region_map(region);
            if let Some(unknown) = self.unknown_regions.get(&region.id) {
                for (key, value) in unknown {
                    map.insert(key.clone(), value.clone());
                }
            }
            regions.insert(region.id.as_str().to_owned(), YamlValue::Map(map));
        }
        root.insert("regions".to_owned(), YamlValue::Map(regions));

        let mut out = String::new();
        write_map(&mut out, &root, 0);
        out
    }
}

/// Import a `regions.yml`, inferring flag types from the YAML value shapes.
pub fn import(text: &str) -> Result<YamlDocument> {
    import_with(text, |_| None)
}

/// Import a `regions.yml`, using `kind_of` to type flag values.
pub fn import_with<F>(text: &str, kind_of: F) -> Result<YamlDocument>
where
    F: Fn(&str) -> Option<FlagKind>,
{
    let lines = tokenize(text)?;
    let mut index = 0;
    let root = if lines.is_empty() {
        YamlValue::Map(BTreeMap::new())
    } else {
        parse_block(&lines, &mut index, lines[0].indent)?
    };
    let YamlValue::Map(root) = root else {
        return Err(Error::Storage(
            "regions.yml must be a mapping at the top level".to_owned(),
        ));
    };

    let mut document = YamlDocument::default();
    let Some(YamlValue::Map(region_map)) = root.get("regions") else {
        for (key, value) in root {
            document.unknown_root.insert(key, value);
        }
        return Ok(document);
    };

    for (id_text, value) in region_map {
        let region = region_from_yaml(id_text, value, &kind_of)?;
        document.regions.push(region);
    }

    for (key, value) in &root {
        if key != "regions" {
            document.unknown_root.insert(key.clone(), value.clone());
        }
    }

    for (id_text, value) in region_map {
        let id = RegionId::new(id_text)?;
        if document.regions.iter().all(|region| region.id != id) {
            continue;
        }
        let YamlValue::Map(map) = value else {
            continue;
        };
        let unknown: BTreeMap<String, YamlValue> = map
            .iter()
            .filter(|(key, _)| !REGION_KEYS.contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        if !unknown.is_empty() {
            document.unknown_regions.insert(id, unknown);
        }
    }

    Ok(document)
}

/// Export regions as `regions.yml` text.
pub fn export(regions: &[Region]) -> String {
    YamlDocument {
        regions: regions.to_vec(),
        unknown_root: BTreeMap::new(),
        unknown_regions: BTreeMap::new(),
    }
    .export()
}

const REGION_KEYS: &[&str] = &[
    "type", "min", "max", "min-y", "max-y", "points", "priority", "flags", "owners", "members",
    "parent",
];

/// One `regions.yml` per world.
#[derive(Clone, Debug)]
pub struct YamlStore {
    root: PathBuf,
}

impl YamlStore {
    /// A store rooted at a directory of world folders.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The file this store uses for a world.
    pub fn path(&self, world: &WorldId) -> PathBuf {
        self.root.join(world_file_stem(world)).join("regions.yml")
    }
}

impl RegionStore for YamlStore {
    fn name(&self) -> &str {
        "yaml"
    }

    fn load(&self, world: &WorldId) -> Result<Vec<Region>> {
        let path = self.path(world);
        match fs::read_to_string(&path) {
            Ok(text) => Ok(import(&text)?.regions),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(Error::Storage(format!("{}: {error}", path.display()))),
        }
    }

    fn save(&self, world: &WorldId, regions: &[Region]) -> Result<()> {
        write_text(&self.path(world), &export(regions))
    }
}

fn write_text(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| Error::Storage(format!("{}: {error}", parent.display())))?;
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, text)
        .map_err(|error| Error::Storage(format!("{}: {error}", temporary.display())))?;
    fs::rename(&temporary, path)
        .map_err(|error| Error::Storage(format!("{}: {error}", path.display())))
}

fn region_from_yaml<F>(id_text: &str, value: &YamlValue, kind_of: &F) -> Result<Region>
where
    F: Fn(&str) -> Option<FlagKind>,
{
    let id = RegionId::new(id_text)?;
    let map = value
        .as_map()
        .ok_or_else(|| Error::Storage(format!("region '{id}' is not a mapping")))?;

    let type_text = map
        .get("type")
        .and_then(YamlValue::as_text)
        .ok_or_else(|| Error::Storage(format!("region '{id}' has no type")))?;
    let shape = match RegionType::parse(type_text)? {
        RegionType::Cuboid => {
            let min = block_pos(map.get("min"), id.as_str(), "min")?;
            let max = block_pos(map.get("max"), id.as_str(), "max")?;
            Shape::cuboid(min, max)
        }
        RegionType::Poly2d => {
            let min_y = required_int(map.get("min-y"), id.as_str(), "min-y")?;
            let max_y = required_int(map.get("max-y"), id.as_str(), "max-y")?;
            let points = map
                .get("points")
                .and_then(YamlValue::as_list)
                .ok_or_else(|| Error::Storage(format!("region '{id}' has no points list")))?;
            let mut vertices = Vec::with_capacity(points.len());
            for point in points {
                vertices.push(vec2(point, id.as_str())?);
            }
            Shape::polygon(vertices, min_y as i32, max_y as i32)?
        }
        RegionType::Global => Shape::global(),
    };

    let priority = required_int(map.get("priority"), id.as_str(), "priority")? as i32;
    let parent = map
        .get("parent")
        .and_then(YamlValue::as_text)
        .map(RegionId::new)
        .transpose()?;

    let mut flags = BTreeMap::new();
    let mut groups = BTreeMap::new();
    if let Some(value) = map.get("flags") {
        let flags_map = value
            .as_map()
            .ok_or_else(|| Error::Storage(format!("region '{id}' flags is not a mapping")))?;
        for (name, value) in flags_map {
            if name.ends_with("-group") {
                let text = value.as_text().ok_or_else(|| {
                    Error::Storage(format!("region '{id}' group flag '{name}' is not text"))
                })?;
                let group = RegionGroup::parse(text).ok_or_else(|| {
                    Error::Storage(format!(
                        "region '{id}' group flag '{name}' has unknown group '{text}'"
                    ))
                })?;
                groups.insert(name.clone(), group);
            } else {
                flags.insert(name.clone(), flag_value(value, kind_of(name))?);
            }
        }
    }

    Ok(Region {
        id,
        shape,
        priority,
        parent,
        flags,
        groups,
        owners: domains_from(map.get("owners"), "owners")?,
        members: domains_from(map.get("members"), "members")?,
    })
}

fn block_pos(value: Option<&YamlValue>, region: &str, field: &str) -> Result<BlockPos> {
    let value = value
        .ok_or_else(|| Error::Storage(format!("region '{region}' has no '{field}' corner")))?;
    if let Some(map) = value.as_map() {
        return Ok(BlockPos::new(
            required_int(map.get("x"), region, field)? as i32,
            required_int(map.get("y"), region, field)? as i32,
            required_int(map.get("z"), region, field)? as i32,
        ));
    }
    if let Some(list) = value.as_list()
        && list.len() == 3
    {
        return Ok(BlockPos::new(
            list[0]
                .as_int()
                .ok_or_else(|| Error::Storage(format!("region '{region}' {field}.x")))?
                as i32,
            list[1]
                .as_int()
                .ok_or_else(|| Error::Storage(format!("region '{region}' {field}.y")))?
                as i32,
            list[2]
                .as_int()
                .ok_or_else(|| Error::Storage(format!("region '{region}' {field}.z")))?
                as i32,
        ));
    }
    Err(Error::Storage(format!(
        "region '{region}' has a malformed '{field}' corner"
    )))
}

fn vec2(value: &YamlValue, region: &str) -> Result<IVec2> {
    if let Some(map) = value.as_map() {
        return Ok(IVec2::new(
            required_int(map.get("x"), region, "point.x")? as i32,
            required_int(map.get("z"), region, "point.z")? as i32,
        ));
    }
    if let Some(list) = value.as_list()
        && list.len() == 2
    {
        return Ok(IVec2::new(
            list[0]
                .as_int()
                .ok_or_else(|| Error::Storage(format!("region '{region}' point.x")))?
                as i32,
            list[1]
                .as_int()
                .ok_or_else(|| Error::Storage(format!("region '{region}' point.z")))?
                as i32,
        ));
    }
    Err(Error::Storage(format!(
        "region '{region}' has a malformed point"
    )))
}

fn required_int(value: Option<&YamlValue>, region: &str, field: &str) -> Result<i64> {
    value
        .and_then(YamlValue::as_int)
        .ok_or_else(|| Error::Storage(format!("region '{region}' has no integer '{field}'")))
}

fn domains_from(value: Option<&YamlValue>, field: &str) -> Result<Domains> {
    let Some(value) = value else {
        return Ok(Domains::default());
    };
    let map = value
        .as_map()
        .ok_or_else(|| Error::Storage(format!("'{field}' is not a mapping")))?;
    let mut domains = Domains::default();
    if let Some(players) = map.get("players") {
        for player in text_list(players, field)? {
            domains.players.insert(player.to_ascii_lowercase());
        }
    }
    for key in ["unique-ids", "unique_ids"] {
        if let Some(ids) = map.get(key) {
            for text in text_list(ids, field)? {
                let unique_id = parse_uuid(&text)
                    .ok_or_else(|| Error::Storage(format!("invalid UUID '{text}' in '{field}'")))?;
                domains.unique_ids.insert(unique_id);
            }
        }
    }
    if let Some(groups) = map.get("groups") {
        for group in text_list(groups, field)? {
            domains.groups.insert(group);
        }
    }
    Ok(domains)
}

fn text_list(value: &YamlValue, field: &str) -> Result<Vec<String>> {
    let list = value
        .as_list()
        .ok_or_else(|| Error::Storage(format!("'{field}' entry is not a list")))?;
    let mut items = Vec::with_capacity(list.len());
    for value in list {
        let text = value
            .as_text()
            .ok_or_else(|| Error::Storage(format!("'{field}' entry is not text")))?;
        if !text.is_empty() {
            items.push(text.to_owned());
        }
    }
    Ok(items)
}

fn flag_value(value: &YamlValue, kind: Option<FlagKind>) -> Result<FlagValue> {
    match kind {
        Some(FlagKind::State) => match value.as_text().map(str::to_ascii_lowercase).as_deref() {
            Some("allow") => Ok(FlagValue::State(State::Allow)),
            Some("deny") => Ok(FlagValue::State(State::Deny)),
            _ => Err(Error::Storage(format!(
                "invalid state flag value {value:?}"
            ))),
        },
        Some(FlagKind::Bool) => value
            .as_bool()
            .map(FlagValue::Bool)
            .ok_or_else(|| Error::Storage(format!("invalid boolean flag value {value:?}"))),
        Some(FlagKind::Int) => value
            .as_int()
            .map(FlagValue::Int)
            .ok_or_else(|| Error::Storage(format!("invalid integer flag value {value:?}"))),
        Some(FlagKind::Float) => value
            .as_number()
            .map(FlagValue::float)
            .ok_or_else(|| Error::Storage(format!("invalid number flag value {value:?}"))),
        Some(FlagKind::Text) => Ok(FlagValue::Text(scalar_text(value)?)),
        Some(FlagKind::Registry) => Ok(FlagValue::Registry(scalar_text(value)?)),
        Some(FlagKind::Set) => {
            let list = value
                .as_list()
                .ok_or_else(|| Error::Storage(format!("invalid set flag value {value:?}")))?;
            let mut set = BTreeSet::new();
            for item in list {
                set.insert(infer_flag_value(item)?);
            }
            Ok(FlagValue::Set(set))
        }
        Some(FlagKind::Location) => {
            let map = value
                .as_map()
                .ok_or_else(|| Error::Storage(format!("invalid location flag value {value:?}")))?;
            Ok(FlagValue::Location(Location {
                world: WorldId::new(required_text(map.get("world"), "location.world")?),
                x: required_number(map.get("x"), "location.x")?,
                y: required_number(map.get("y"), "location.y")?,
                z: required_number(map.get("z"), "location.z")?,
                yaw: required_number(map.get("yaw"), "location.yaw")? as f32,
                pitch: required_number(map.get("pitch"), "location.pitch")? as f32,
            }))
        }
        Some(FlagKind::Vector) => {
            let map = value
                .as_map()
                .ok_or_else(|| Error::Storage(format!("invalid vector flag value {value:?}")))?;
            Ok(FlagValue::Vector(BlockPos::new(
                required_int(map.get("x"), "vector", "x")? as i32,
                required_int(map.get("y"), "vector", "y")? as i32,
                required_int(map.get("z"), "vector", "z")? as i32,
            )))
        }
        None => infer_flag_value(value),
    }
}

fn infer_flag_value(value: &YamlValue) -> Result<FlagValue> {
    match value {
        YamlValue::Bool(value) => Ok(FlagValue::Bool(*value)),
        YamlValue::Int(value) => Ok(FlagValue::Int(*value)),
        YamlValue::Float(value) => Ok(FlagValue::float(*value)),
        YamlValue::Text(text) => match text.to_ascii_lowercase().as_str() {
            "allow" => Ok(FlagValue::State(State::Allow)),
            "deny" => Ok(FlagValue::State(State::Deny)),
            _ => Ok(FlagValue::Text(text.clone())),
        },
        YamlValue::List(values) => {
            let mut set = BTreeSet::new();
            for value in values {
                set.insert(infer_flag_value(value)?);
            }
            Ok(FlagValue::Set(set))
        }
        YamlValue::Map(map) => {
            if map.contains_key("world") {
                Ok(FlagValue::Location(Location {
                    world: WorldId::new(required_text(map.get("world"), "location.world")?),
                    x: required_number(map.get("x"), "location.x")?,
                    y: required_number(map.get("y"), "location.y")?,
                    z: required_number(map.get("z"), "location.z")?,
                    yaw: required_number(map.get("yaw"), "location.yaw")? as f32,
                    pitch: required_number(map.get("pitch"), "location.pitch")? as f32,
                }))
            } else {
                Ok(FlagValue::Vector(BlockPos::new(
                    required_int(map.get("x"), "vector", "x")? as i32,
                    required_int(map.get("y"), "vector", "y")? as i32,
                    required_int(map.get("z"), "vector", "z")? as i32,
                )))
            }
        }
        YamlValue::Null => Err(Error::Storage("a flag value cannot be null".to_owned())),
    }
}

fn required_text(value: Option<&YamlValue>, field: &str) -> Result<String> {
    value
        .and_then(YamlValue::as_text)
        .map(str::to_owned)
        .ok_or_else(|| Error::Storage(format!("missing text field '{field}'")))
}

fn required_number(value: Option<&YamlValue>, field: &str) -> Result<f64> {
    value
        .and_then(YamlValue::as_number)
        .ok_or_else(|| Error::Storage(format!("missing number field '{field}'")))
}

fn scalar_text(value: &YamlValue) -> Result<String> {
    Ok(match value {
        YamlValue::Text(text) => text.clone(),
        YamlValue::Int(value) => value.to_string(),
        YamlValue::Float(value) => value.to_string(),
        YamlValue::Bool(value) => value.to_string(),
        other => return Err(Error::Storage(format!("expected text, got {other:?}"))),
    })
}

fn region_map(region: &Region) -> BTreeMap<String, YamlValue> {
    let mut map = BTreeMap::new();
    match &region.shape {
        Shape::Cuboid { min, max } => {
            map.insert("type".to_owned(), YamlValue::Text("cuboid".to_owned()));
            map.insert("min".to_owned(), block_pos_value(*min));
            map.insert("max".to_owned(), block_pos_value(*max));
        }
        Shape::Poly2d {
            points,
            min_y,
            max_y,
        } => {
            map.insert("type".to_owned(), YamlValue::Text("poly2d".to_owned()));
            map.insert("min-y".to_owned(), YamlValue::Int(i64::from(*min_y)));
            map.insert("max-y".to_owned(), YamlValue::Int(i64::from(*max_y)));
            map.insert(
                "points".to_owned(),
                YamlValue::List(
                    points
                        .iter()
                        .map(|point| {
                            let mut value = BTreeMap::new();
                            value.insert("x".to_owned(), YamlValue::Int(i64::from(point.x)));
                            value.insert("z".to_owned(), YamlValue::Int(i64::from(point.y)));
                            YamlValue::Map(value)
                        })
                        .collect(),
                ),
            );
        }
        Shape::Global => {
            map.insert("type".to_owned(), YamlValue::Text("global".to_owned()));
        }
    }

    map.insert(
        "priority".to_owned(),
        YamlValue::Int(i64::from(region.priority)),
    );

    let mut flags = BTreeMap::new();
    for (name, value) in &region.flags {
        flags.insert(name.clone(), flag_value_yaml(value));
    }
    for (name, group) in &region.groups {
        flags.insert(name.clone(), YamlValue::Text(group.as_str().to_owned()));
    }
    map.insert("flags".to_owned(), YamlValue::Map(flags));
    map.insert("owners".to_owned(), domain_yaml(&region.owners));
    map.insert("members".to_owned(), domain_yaml(&region.members));
    if let Some(parent) = &region.parent {
        map.insert(
            "parent".to_owned(),
            YamlValue::Text(parent.as_str().to_owned()),
        );
    }
    map
}

fn block_pos_value(pos: BlockPos) -> YamlValue {
    let mut map = BTreeMap::new();
    map.insert("x".to_owned(), YamlValue::Int(i64::from(pos.x)));
    map.insert("y".to_owned(), YamlValue::Int(i64::from(pos.y)));
    map.insert("z".to_owned(), YamlValue::Int(i64::from(pos.z)));
    YamlValue::Map(map)
}

fn domain_yaml(domains: &Domains) -> YamlValue {
    let mut map = BTreeMap::new();
    if !domains.players.is_empty() {
        map.insert(
            "players".to_owned(),
            YamlValue::List(
                domains
                    .players
                    .iter()
                    .map(|player| YamlValue::Text(player.clone()))
                    .collect(),
            ),
        );
    }
    if !domains.unique_ids.is_empty() {
        map.insert(
            "unique-ids".to_owned(),
            YamlValue::List(
                domains
                    .unique_ids
                    .iter()
                    .map(|unique_id| YamlValue::Text(format_uuid(*unique_id)))
                    .collect(),
            ),
        );
    }
    if !domains.groups.is_empty() {
        map.insert(
            "groups".to_owned(),
            YamlValue::List(
                domains
                    .groups
                    .iter()
                    .map(|group| YamlValue::Text(group.clone()))
                    .collect(),
            ),
        );
    }
    YamlValue::Map(map)
}

fn flag_value_yaml(value: &FlagValue) -> YamlValue {
    match value {
        FlagValue::State(state) => YamlValue::Text(state.to_string()),
        FlagValue::Bool(value) => YamlValue::Bool(*value),
        FlagValue::Int(value) => YamlValue::Int(*value),
        FlagValue::Float(value) => YamlValue::Float(value.0),
        FlagValue::Text(text) => YamlValue::Text(text.clone()),
        FlagValue::Set(values) => YamlValue::List(values.iter().map(flag_value_yaml).collect()),
        FlagValue::Location(location) => {
            let mut map = BTreeMap::new();
            map.insert(
                "world".to_owned(),
                YamlValue::Text(location.world.as_str().to_owned()),
            );
            map.insert("x".to_owned(), YamlValue::Float(location.x));
            map.insert("y".to_owned(), YamlValue::Float(location.y));
            map.insert("z".to_owned(), YamlValue::Float(location.z));
            map.insert("yaw".to_owned(), YamlValue::Float(f64::from(location.yaw)));
            map.insert(
                "pitch".to_owned(),
                YamlValue::Float(f64::from(location.pitch)),
            );
            YamlValue::Map(map)
        }
        FlagValue::Vector(vector) => block_pos_value(*vector),
        FlagValue::Registry(id) => YamlValue::Text(id.clone()),
    }
}

fn parse_uuid(text: &str) -> Option<u128> {
    let mut hex = String::with_capacity(32);
    for ch in text.chars() {
        if ch == '-' {
            continue;
        }
        if !ch.is_ascii_hexdigit() {
            return None;
        }
        hex.push(ch);
    }
    if hex.len() != 32 {
        return None;
    }
    u128::from_str_radix(&hex, 16).ok()
}

fn format_uuid(value: u128) -> String {
    let hex = format!("{value:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

#[derive(Clone, Debug)]
struct Line {
    indent: usize,
    text: String,
}

fn tokenize(input: &str) -> Result<Vec<Line>> {
    let mut lines = Vec::new();
    for raw in input.lines() {
        let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
        let stripped = strip_comment(raw);
        if stripped.trim().is_empty() {
            continue;
        }
        let leading = stripped.len() - stripped.trim_start_matches([' ', '\t']).len();
        if stripped[..leading].contains('\t') {
            return Err(Error::Storage(
                "regions.yml may not indent with tabs".to_owned(),
            ));
        }
        lines.push(Line {
            indent: leading,
            text: stripped[leading..].trim_end().to_owned(),
        });
    }
    Ok(lines)
}

fn strip_comment(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut quote = 0u8;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        match quote {
            0 => {
                if ch == '\'' {
                    quote = b'\'';
                    out.push(ch);
                } else if ch == '"' {
                    quote = b'"';
                    out.push(ch);
                } else if ch == '#'
                    && (index == 0
                        || line[..index]
                            .chars()
                            .next_back()
                            .is_none_or(char::is_whitespace))
                {
                    break;
                } else {
                    out.push(ch);
                }
            }
            b'\'' => {
                out.push(ch);
                if ch == '\'' {
                    quote = 0;
                }
            }
            _ => {
                out.push(ch);
                if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    quote = 0;
                }
            }
        }
    }
    out
}

fn parse_block(lines: &[Line], index: &mut usize, indent: usize) -> Result<YamlValue> {
    if *index >= lines.len() || lines[*index].indent < indent {
        return Ok(YamlValue::Null);
    }
    if lines[*index].text.starts_with('-') {
        parse_sequence(lines, index, indent)
    } else {
        parse_mapping(lines, index, indent)
    }
}

fn parse_mapping(lines: &[Line], index: &mut usize, indent: usize) -> Result<YamlValue> {
    let mut map = BTreeMap::new();
    while *index < lines.len() {
        let line = &lines[*index];
        if line.indent < indent || line.text.starts_with('-') {
            break;
        }
        if line.indent > indent {
            return Err(Error::Storage(format!(
                "unexpected indentation in regions.yml near '{}'",
                line.text
            )));
        }
        let (key, rest) = split_key(&line.text)?;
        *index += 1;
        let value = if rest.is_empty() {
            let child = lines.get(*index).filter(|line| {
                line.indent > indent || (line.indent == indent && line.text.starts_with('-'))
            });
            if let Some(line) = child {
                let child_indent = line.indent;
                parse_block(lines, index, child_indent)?
            } else {
                YamlValue::Null
            }
        } else {
            parse_flow(rest)?
        };
        map.insert(key, value);
    }
    Ok(YamlValue::Map(map))
}

fn parse_sequence(lines: &[Line], index: &mut usize, indent: usize) -> Result<YamlValue> {
    let mut values = Vec::new();
    while *index < lines.len() {
        let line = &lines[*index];
        if line.indent != indent || !line.text.starts_with('-') {
            break;
        }
        let rest = line.text[1..].trim_start();
        *index += 1;
        if rest.is_empty() {
            if *index < lines.len() && lines[*index].indent > indent {
                let child_indent = lines[*index].indent;
                values.push(parse_block(lines, index, child_indent)?);
            } else {
                values.push(YamlValue::Null);
            }
            continue;
        }

        if let Ok((key, tail)) = split_key(rest) {
            let mut map = BTreeMap::new();
            let value = if tail.is_empty() {
                if *index < lines.len() && lines[*index].indent > indent {
                    let child_indent = lines[*index].indent;
                    parse_block(lines, index, child_indent)?
                } else {
                    YamlValue::Null
                }
            } else {
                parse_flow(tail)?
            };
            map.insert(key, value);
            if *index < lines.len() && lines[*index].indent > indent {
                let child_indent = lines[*index].indent;
                let more = parse_block(lines, index, child_indent)?;
                if let YamlValue::Map(more) = more {
                    map.extend(more);
                } else {
                    return Err(Error::Storage(
                        "a list item mixed a mapping with a sequence".to_owned(),
                    ));
                }
            }
            values.push(YamlValue::Map(map));
        } else {
            values.push(parse_flow(rest)?);
        }
    }
    Ok(YamlValue::List(values))
}

fn split_key(text: &str) -> Result<(String, &str)> {
    let mut quote = 0u8;
    let mut escaped = false;
    for (index, ch) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match quote {
            0 => {
                if ch == '\'' {
                    quote = b'\'';
                } else if ch == '"' {
                    quote = b'"';
                } else if ch == ':' {
                    let after = &text[index + 1..];
                    if after.is_empty() || after.chars().next().is_none_or(char::is_whitespace) {
                        let key = unquote(text[..index].trim())?;
                        return Ok((key, after.trim()));
                    }
                }
            }
            b'\'' => {
                if ch == '\'' {
                    quote = 0;
                }
            }
            _ => {
                if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    quote = 0;
                }
            }
        }
    }
    Err(Error::Storage(format!(
        "expected 'key: value' in regions.yml, got '{text}'"
    )))
}

fn parse_flow(text: &str) -> Result<YamlValue> {
    let mut flow = Flow {
        chars: text.chars().collect(),
        position: 0,
    };
    let value = flow.value()?;
    flow.whitespace();
    if flow.position != flow.chars.len() {
        return Err(Error::Storage(format!(
            "trailing characters after YAML value in '{text}'"
        )));
    }
    Ok(value)
}

struct Flow {
    chars: Vec<char>,
    position: usize,
}

impl Flow {
    fn whitespace(&mut self) {
        while self
            .chars
            .get(self.position)
            .is_some_and(|ch| ch.is_whitespace())
        {
            self.position += 1;
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.position).copied()
    }

    fn value(&mut self) -> Result<YamlValue> {
        self.whitespace();
        match self.peek() {
            Some('{') => self.mapping(),
            Some('[') => self.sequence(),
            Some('\'') => self.single_quoted(),
            Some('"') => self.double_quoted(),
            Some(_) => self.plain(),
            None => Ok(YamlValue::Null),
        }
    }

    fn mapping(&mut self) -> Result<YamlValue> {
        self.position += 1;
        let mut map = BTreeMap::new();
        loop {
            self.whitespace();
            match self.peek() {
                Some('}') => {
                    self.position += 1;
                    return Ok(YamlValue::Map(map));
                }
                None => return Err(Error::Storage("unterminated flow mapping".to_owned())),
                _ => {}
            }
            let key = self.key()?;
            self.whitespace();
            if self.peek() != Some(':') {
                return Err(Error::Storage("expected ':' in flow mapping".to_owned()));
            }
            self.position += 1;
            let value = self.value()?;
            map.insert(key, value);
            self.whitespace();
            match self.peek() {
                Some(',') => self.position += 1,
                Some('}') => {}
                _ => {
                    return Err(Error::Storage(
                        "expected ',' or '}' in flow mapping".to_owned(),
                    ));
                }
            }
        }
    }

    fn sequence(&mut self) -> Result<YamlValue> {
        self.position += 1;
        let mut values = Vec::new();
        loop {
            self.whitespace();
            match self.peek() {
                Some(']') => {
                    self.position += 1;
                    return Ok(YamlValue::List(values));
                }
                None => return Err(Error::Storage("unterminated flow sequence".to_owned())),
                _ => {}
            }
            values.push(self.value()?);
            self.whitespace();
            match self.peek() {
                Some(',') => self.position += 1,
                Some(']') => {}
                _ => {
                    return Err(Error::Storage(
                        "expected ',' or ']' in flow sequence".to_owned(),
                    ));
                }
            }
        }
    }

    fn key(&mut self) -> Result<String> {
        self.whitespace();
        match self.peek() {
            Some('\'') => Ok(self.take_single()?),
            Some('"') => Ok(self.take_double()?),
            _ => {
                let start = self.position;
                while let Some(ch) = self.peek() {
                    if ch == ':' || ch == ',' || ch == '}' || ch == ']' {
                        break;
                    }
                    self.position += 1;
                }
                let key: String = self.chars[start..self.position].iter().collect();
                Ok(key.trim().to_owned())
            }
        }
    }

    fn single_quoted(&mut self) -> Result<YamlValue> {
        Ok(YamlValue::Text(self.take_single()?))
    }

    fn double_quoted(&mut self) -> Result<YamlValue> {
        Ok(YamlValue::Text(self.take_double()?))
    }

    fn take_single(&mut self) -> Result<String> {
        self.position += 1;
        let mut text = String::new();
        while let Some(ch) = self.peek() {
            self.position += 1;
            if ch == '\'' {
                if self.peek() == Some('\'') {
                    text.push('\'');
                    self.position += 1;
                } else {
                    return Ok(text);
                }
            } else {
                text.push(ch);
            }
        }
        Err(Error::Storage("unterminated quoted string".to_owned()))
    }

    fn take_double(&mut self) -> Result<String> {
        self.position += 1;
        let mut text = String::new();
        while let Some(ch) = self.peek() {
            self.position += 1;
            match ch {
                '"' => return Ok(text),
                '\\' => {
                    let Some(escaped) = self.peek() else {
                        break;
                    };
                    self.position += 1;
                    text.push(match escaped {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        '"' => '"',
                        '\\' => '\\',
                        other => other,
                    });
                }
                _ => text.push(ch),
            }
        }
        Err(Error::Storage("unterminated quoted string".to_owned()))
    }

    fn plain(&mut self) -> Result<YamlValue> {
        let start = self.position;
        while let Some(ch) = self.peek() {
            if ch == ',' || ch == ']' || ch == '}' {
                break;
            }
            self.position += 1;
        }
        let text: String = self.chars[start..self.position].iter().collect();
        Ok(scalar(text.trim()))
    }
}

fn scalar(text: &str) -> YamlValue {
    if text.is_empty() || matches!(text, "~" | "null" | "Null" | "NULL") {
        YamlValue::Null
    } else if matches!(text, "true" | "True" | "TRUE" | "yes" | "Yes" | "on" | "On") {
        YamlValue::Bool(true)
    } else if matches!(
        text,
        "false" | "False" | "FALSE" | "no" | "No" | "off" | "Off"
    ) {
        YamlValue::Bool(false)
    } else if text == ".nan" {
        YamlValue::Float(f64::NAN)
    } else if matches!(text, ".inf" | "+.inf") {
        YamlValue::Float(f64::INFINITY)
    } else if text == "-.inf" {
        YamlValue::Float(f64::NEG_INFINITY)
    } else if let Ok(value) = text.parse::<i64>() {
        YamlValue::Int(value)
    } else if let Ok(value) = text.parse::<f64>() {
        YamlValue::Float(value)
    } else {
        YamlValue::Text(text.to_owned())
    }
}

fn unquote(text: &str) -> Result<String> {
    if text.starts_with('\'') && text.ends_with('\'') && text.len() >= 2 {
        return Ok(text[1..text.len() - 1].replace("''", "'"));
    }
    if text.starts_with('"') && text.ends_with('"') && text.len() >= 2 {
        let inner = &text[1..text.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                if let Some(escaped) = chars.next() {
                    out.push(match escaped {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        other => other,
                    });
                }
            } else {
                out.push(ch);
            }
        }
        return Ok(out);
    }
    Ok(text.to_owned())
}

fn write_map(out: &mut String, map: &BTreeMap<String, YamlValue>, indent: usize) {
    for (key, value) in map {
        out.push_str(&" ".repeat(indent));
        out.push_str(&yaml_key(key));
        match value {
            YamlValue::Map(inner) if !inner.is_empty() => {
                out.push_str(":\n");
                write_map(out, inner, indent + 4);
            }
            other => {
                out.push_str(": ");
                out.push_str(&flow(other));
                out.push('\n');
            }
        }
    }
}

fn flow(value: &YamlValue) -> String {
    match value {
        YamlValue::Null => "null".to_owned(),
        YamlValue::Bool(value) => value.to_string(),
        YamlValue::Int(value) => value.to_string(),
        YamlValue::Float(value) => yaml_float(*value),
        YamlValue::Text(text) => yaml_text(text),
        YamlValue::List(values) => {
            let items: Vec<String> = values.iter().map(flow).collect();
            format!("[{}]", items.join(", "))
        }
        YamlValue::Map(map) => {
            let items: Vec<String> = map
                .iter()
                .map(|(key, value)| format!("{}: {}", yaml_key(key), flow(value)))
                .collect();
            format!("{{{}}}", items.join(", "))
        }
    }
}

fn yaml_float(value: f64) -> String {
    if value.is_nan() {
        ".nan".to_owned()
    } else if value == f64::INFINITY {
        ".inf".to_owned()
    } else if value == f64::NEG_INFINITY {
        "-.inf".to_owned()
    } else if value.fract() == 0.0 && value.abs() < 1e16 {
        format!("{value:.1}")
    } else {
        value.to_string()
    }
}

fn yaml_key(key: &str) -> String {
    if !key.is_empty()
        && key
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))
    {
        key.to_owned()
    } else {
        format!("\"{}\"", escape_text(key))
    }
}

fn yaml_text(text: &str) -> String {
    let ambiguous = text.is_empty()
        || text != text.trim()
        || text.parse::<i64>().is_ok()
        || text.parse::<f64>().is_ok()
        || matches!(
            text.to_ascii_lowercase().as_str(),
            "true" | "false" | "yes" | "no" | "on" | "off" | "null" | "~"
        )
        || text.chars().any(|ch| {
            ch.is_whitespace()
                || matches!(
                    ch,
                    ':' | '#'
                        | '{'
                        | '}'
                        | '['
                        | ']'
                        | ','
                        | '&'
                        | '*'
                        | '!'
                        | '|'
                        | '>'
                        | '\''
                        | '"'
                        | '%'
                        | '@'
                        | '`'
                )
        });
    if ambiguous {
        format!("\"{}\"", escape_text(text))
    } else {
        text.to_owned()
    }
}

fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}
