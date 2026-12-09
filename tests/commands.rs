//! Wave 3 `/rg` command surface: router, permission gates and the core
//! subcommands, against the real region manager and a fake host.
//!
//! Owner: lanes **W3-A**..**W3-D**. Message text is asserted as a substring,
//! never as a formatted line.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use sunrise_worldguard::command::CommandHost;
use sunrise_worldguard::command::lifecycle::{REGION_ALIASES, dispatch, region_commands};
use sunrise_worldguard::config::WorldConfig;
use sunrise_worldguard::error::{Error, Result};
use sunrise_worldguard::flag::{self, ParseContext, RegionGroup};
use sunrise_worldguard::geom::{BlockPos, IVec2};
use sunrise_worldguard::ids::{RegionId, WorldId};
use sunrise_worldguard::manager::RegionManager;
use sunrise_worldguard::query::ApplicableRegionSet;
use sunrise_worldguard::region::{Region, Shape};
use sunrise_worldguard::store::RegionStore;

#[derive(Clone, Default)]
struct NullStore;

impl RegionStore for NullStore {
    fn name(&self) -> &str {
        "test:null"
    }

    fn load(&self, _world: &WorldId) -> Result<Vec<Region>> {
        Ok(Vec::new())
    }

    fn save(&self, _world: &WorldId, _regions: &[Region]) -> Result<()> {
        Ok(())
    }
}

type Manager = RegionManager<NullStore>;

struct TestHost {
    world: WorldId,
    manager: Manager,
    actor: String,
    player: bool,
    position: Option<BlockPos>,
    allowed: Option<BTreeSet<String>>,
    denied_flags: BTreeSet<String>,
    config: WorldConfig,
    selection: Option<Shape>,
    bypass: bool,
    teleported: Option<BlockPos>,
    told: Vec<String>,
}

impl TestHost {
    fn new() -> Self {
        let world = WorldId::new("minecraft:overworld");
        Self {
            manager: Manager::new(world.clone(), NullStore),
            world,
            actor: "alice".to_owned(),
            player: true,
            position: None,
            allowed: None,
            denied_flags: BTreeSet::new(),
            config: WorldConfig::default(),
            selection: None,
            bypass: false,
            teleported: None,
            told: Vec::new(),
        }
    }

    fn console() -> Self {
        let mut host = Self::new();
        host.player = false;
        host
    }

    fn allow_only(mut self, actions: &[&str]) -> Self {
        self.allowed = Some(actions.iter().map(|action| (*action).to_owned()).collect());
        self
    }

    fn deny_flag(mut self, flag: &str) -> Self {
        self.denied_flags.insert(flag.to_owned());
        self
    }

    fn with_region(mut self, region: Region) -> Self {
        self.manager
            .add(region)
            .expect("the test host adds valid regions");
        self
    }

    fn select(&mut self, shape: Shape) {
        self.selection = Some(shape);
    }

    fn region(&self, id: &str) -> &Region {
        self.manager.get(id).expect("the test region exists")
    }
}

impl CommandHost for TestHost {
    fn world(&self) -> &WorldId {
        &self.world
    }

    fn world_exists(&self, name: &str) -> bool {
        name == self.world.as_str() || name == "minecraft:the_nether"
    }

    fn use_world(&mut self, name: &str) -> Result<()> {
        if !self.world_exists(name) {
            return Err(Error::Usage(format!("No world named '{name}'")));
        }
        self.world = WorldId::new(name);
        Ok(())
    }

    fn actor_name(&self) -> &str {
        &self.actor
    }

    fn actor_is_player(&self) -> bool {
        self.player
    }

    fn actor_position(&self) -> Option<BlockPos> {
        self.position
    }

    fn may(&self, action: &str, region: Option<&Region>) -> bool {
        if let Some(allowed) = &self.allowed
            && !allowed.contains(action)
        {
            return false;
        }
        if let Some(region) = region
            && self.actor == "bob"
            && region.owners.contains_player("alice")
            && !region.owners.contains_player("bob")
        {
            return false;
        }
        true
    }

    fn may_set_flag(&self, _region: &Region, flag: &str, _value: Option<&str>) -> bool {
        !self.denied_flags.contains(flag)
    }

    fn config(&self) -> &WorldConfig {
        &self.config
    }

    fn region(&self, id: &str) -> Option<&Region> {
        self.manager.get(id)
    }

    fn region_ids(&self) -> Vec<RegionId> {
        self.manager
            .regions()
            .into_iter()
            .map(|region| region.id.clone())
            .collect()
    }

    fn add_region(&mut self, region: Region) -> Result<()> {
        self.manager.add(region)
    }

    fn update_region(&mut self, region: Region) -> Result<()> {
        self.manager.add(region)
    }

    fn remove_region(&mut self, id: &str, unload_children: bool) -> Result<Vec<Region>> {
        let strategy = if unload_children {
            sunrise_worldguard::index::RemovalStrategy::UnremoveChildren
        } else {
            sunrise_worldguard::index::RemovalStrategy::RemoveChildren
        };
        self.manager.remove(id, strategy)
    }

    fn set_flag(
        &mut self,
        id: &str,
        name: &str,
        value: Option<&str>,
        group: Option<&str>,
    ) -> Result<String> {
        let spec = flag::get(name).ok_or_else(|| Error::UnknownFlag(name.to_owned()))?;
        let mut region = match self.manager.get(id) {
            Some(region) => region.clone(),
            None if id == sunrise_worldguard::ids::GLOBAL_REGION_ID => Region::global(),
            None => return Err(Error::UnknownRegion(RegionId::new(id)?)),
        };

        if value.is_none() && group.is_none() {
            region.flags.remove(name);
            region.groups.remove(&spec.group_name());
            self.manager.add(region)?;
            return Ok(String::new());
        }

        if let Some(raw) = group {
            let parsed = RegionGroup::parse(raw)
                .ok_or_else(|| Error::Usage(format!("Invalid region group '{raw}'")))?;
            if parsed == spec.group_default {
                region.groups.remove(&spec.group_name());
            } else {
                region.groups.insert(spec.group_name(), parsed);
            }
        }

        let rendered = match value {
            Some(raw) => {
                let context = ParseContext {
                    world: Some(&self.world),
                    ..ParseContext::default()
                };
                match flag::parse_with(spec, raw, &context)? {
                    Some(parsed) => {
                        let rendered = flag::marshal(&parsed);
                        region.flags.insert(name.to_owned(), parsed);
                        rendered
                    }
                    None => {
                        region.flags.remove(name);
                        "null".to_owned()
                    }
                }
            }
            None => String::new(),
        };
        self.manager.add(region)?;
        Ok(rendered)
    }

    fn set_priority(&mut self, id: &str, priority: i32) -> Result<()> {
        self.manager.set_priority(id, priority)
    }

    fn set_parent(&mut self, id: &str, parent: Option<&str>) -> Result<()> {
        self.manager.set_parent(id, parent)
    }

    fn add_domains(&mut self, id: &str, owners: bool, names: &[String]) -> Result<()> {
        self.manager.update(id, |region| {
            let domain = if owners {
                &mut region.owners
            } else {
                &mut region.members
            };
            for name in names {
                domain.players.insert(name.to_ascii_lowercase());
            }
        })
    }

    fn remove_domains(&mut self, id: &str, owners: bool, names: &[String]) -> Result<()> {
        self.manager.update(id, |region| {
            let domain = if owners {
                &mut region.owners
            } else {
                &mut region.members
            };
            for name in names {
                domain.players.remove(&name.to_ascii_lowercase());
            }
        })
    }

    fn query_at(&self, pos: BlockPos) -> Box<dyn ApplicableRegionSet + '_> {
        self.manager.applicable(pos)
    }

    fn selection(&self) -> Option<Shape> {
        self.selection.clone()
    }

    fn set_selection(&mut self, shape: &Shape) -> Result<()> {
        self.selection = Some(shape.clone());
        Ok(())
    }

    fn teleport(&mut self, pos: BlockPos) {
        self.teleported = Some(pos);
    }

    fn bypass(&self) -> bool {
        self.bypass
    }

    fn toggle_bypass(&mut self) -> Result<bool> {
        self.bypass = !self.bypass;
        Ok(self.bypass)
    }

    fn load(&mut self) -> Result<()> {
        Ok(())
    }

    fn save(&mut self) -> Result<()> {
        Ok(())
    }

    fn flags(&self) -> &'static [(&'static str, bool)] {
        static FLAGS: OnceLock<&'static [(&'static str, bool)]> = OnceLock::new();
        FLAGS.get_or_init(|| {
            let flags: Vec<(&'static str, bool)> =
                flag::all().iter().map(|spec| (spec.name, true)).collect();
            Box::leak(flags.into_boxed_slice())
        })
    }

    fn tell(&mut self, text: &str) {
        self.told.push(text.to_owned());
    }
}

fn pos(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn cuboid(id: &str, min: BlockPos, max: BlockPos) -> Region {
    Region::new(RegionId::new(id).unwrap(), Shape::cuboid(min, max))
}

fn unit(id: &str) -> Region {
    cuboid(id, pos(0, 0, 0), pos(1, 1, 1))
}

fn run(host: &mut TestHost, line: &str) -> Result<Vec<String>> {
    dispatch(line, host).map(|reply| reply.lines)
}

fn text(lines: &[String]) -> String {
    lines.join("\n")
}

fn expect_error(host: &mut TestHost, line: &str) -> String {
    run(host, line)
        .expect_err("the command should have been refused")
        .to_string()
}

#[test]
fn every_leaf_resolves_by_root_and_alias() {
    let index = region_commands();
    for name in [
        "define",
        "def",
        "d",
        "create",
        "redefine",
        "update",
        "move",
        "claim",
        "select",
        "sel",
        "s",
        "info",
        "i",
        "list",
        "flag",
        "f",
        "setpriority",
        "priority",
        "pri",
        "setparent",
        "parent",
        "par",
        "remove",
        "delete",
        "del",
        "rem",
        "teleport",
        "tp",
        "addmember",
        "am",
        "addowner",
        "ao",
        "removemember",
        "rm",
        "removeowner",
        "ro",
        "toggle-bypass",
        "bypass",
    ] {
        assert!(index.get(name).is_some(), "{name} should resolve");
    }
    for alias in REGION_ALIASES {
        assert!(matches!(*alias, "region" | "regions" | "rg"));
    }
}

#[test]
fn the_router_helps_and_rejects_unknown_leaves() {
    let mut host = TestHost::new();
    let help = text(&run(&mut host, "help").unwrap());
    assert!(help.contains("/rg define"), "{help}");
    assert!(help.contains("/rg teleport"), "{help}");

    let empty = text(&run(&mut host, "").unwrap());
    assert!(empty.contains("Region commands:"), "{empty}");

    let error = expect_error(&mut host, "frobnicate");
    assert!(error.contains("Unknown /rg command"), "{error}");
}

#[test]
fn the_router_parses_leaf_flags_and_arity() {
    let mut host = TestHost::new();
    let error = expect_error(&mut host, "define");
    assert!(error.contains("Usage: /rg define"), "{error}");

    let error = expect_error(&mut host, "remove a b");
    assert!(error.contains("Usage: /rg remove"), "{error}");

    let error = expect_error(&mut host, "define -z spawn");
    assert!(error.contains("Unknown flag -z"), "{error}");
}

#[test]
fn a_console_must_name_the_world() {
    let mut host = TestHost::console();
    let error = expect_error(&mut host, "list");
    assert!(
        error.contains("Please specify the world with -w"),
        "{error}"
    );

    host.select(Shape::cuboid(pos(0, 0, 0), pos(1, 1, 1)));
    let lines = run(&mut host, "define -w minecraft:the_nether spawn").unwrap();
    assert!(
        text(&lines).contains("A new region has been made"),
        "{lines:?}"
    );
    assert_eq!(host.world.as_str(), "minecraft:the_nether");
}

#[test]
fn define_creates_from_selection_with_owners() {
    let mut host = TestHost::new();
    host.select(Shape::cuboid(pos(0, 0, 0), pos(4, 4, 4)));

    let lines = run(&mut host, "define spawn Alice Bob").unwrap();
    assert!(text(&lines).contains("A new region has been made named 'spawn'"));
    let region = host.region("spawn");
    assert_eq!(region.shape, Shape::cuboid(pos(0, 0, 0), pos(4, 4, 4)));
    assert!(region.owners.contains_player("alice"));
    assert!(region.owners.contains_player("bob"));
}

#[test]
fn define_rejects_a_second_region_with_the_same_id() {
    let mut host = TestHost::new().with_region(unit("spawn"));
    host.select(Shape::cuboid(pos(0, 0, 0), pos(1, 1, 1)));
    let error = expect_error(&mut host, "define spawn");
    assert!(error.contains("already exists"), "{error}");
}

#[test]
fn define_requires_a_selection_and_a_permission() {
    let mut host = TestHost::new();
    let error = expect_error(&mut host, "define spawn");
    assert!(error.contains("Please select an area first"), "{error}");

    let mut host = TestHost::new().allow_only(&["list"]);
    host.select(Shape::cuboid(pos(0, 0, 0), pos(1, 1, 1)));
    let error = expect_error(&mut host, "define spawn");
    assert!(error.contains("Missing permission"), "{error}");
}

#[test]
fn define_with_g_creates_a_global_region() {
    let mut host = TestHost::new();
    let lines = run(&mut host, "define -g rules").unwrap();
    assert!(text(&lines).contains("A new region has been made"));
    assert!(!host.region("rules").is_physical());
    assert_eq!(host.region("rules").region_type().as_str(), "global");
}

#[test]
fn redefine_keeps_flags_domains_parent_and_priority() {
    let host = TestHost::new().with_region(unit("parent"));
    let mut child = cuboid("child", pos(2, 2, 2), pos(3, 3, 3));
    child.priority = 42;
    child.parent = Some(RegionId::new("parent").unwrap());
    child.flags.insert(
        "greeting".to_owned(),
        flag::parse(flag::get("greeting").unwrap(), "hello")
            .unwrap()
            .unwrap(),
    );
    child.members.players.insert("bob".to_owned());
    let mut host = host.with_region(child);
    host.select(Shape::cuboid(pos(10, 10, 10), pos(12, 12, 12)));

    let lines = run(&mut host, "redefine child").unwrap();
    assert!(text(&lines).contains("updated with a new area"));
    let region = host.region("child");
    assert_eq!(
        region.shape,
        Shape::cuboid(pos(10, 10, 10), pos(12, 12, 12))
    );
    assert_eq!(region.priority, 42);
    assert_eq!(region.parent.as_ref().map(RegionId::as_str), Some("parent"));
    assert!(region.flags.contains_key("greeting"));
    assert!(region.members.contains_player("bob"));
}

#[test]
fn claim_adds_the_actor_as_owner_and_rejects_unowned_overlap() {
    let mut host = TestHost::new();
    host.select(Shape::cuboid(pos(0, 0, 0), pos(1, 1, 1)));
    let lines = run(&mut host, "claim home").unwrap();
    assert!(text(&lines).contains("has been claimed"));
    assert!(host.region("home").owners.contains_player("alice"));

    let mut host = TestHost::new().with_region(unit("bobs"));
    host.select(Shape::cuboid(pos(0, 0, 0), pos(1, 1, 1)));
    let error = expect_error(&mut host, "claim mine");
    assert!(
        error.contains("overlaps with someone else's region"),
        "{error}"
    );
}

#[test]
fn claim_checks_volume_count_and_inside_existing() {
    let mut host = TestHost::new();
    host.config.max_claim_volume = 4;
    host.select(Shape::cuboid(pos(0, 0, 0), pos(4, 4, 4)));
    let error = expect_error(&mut host, "claim too_big");
    assert!(error.contains("too large to claim"), "{error}");

    let mut host = TestHost::new();
    host.config.max_region_count_per_player = 1;
    let mut owned = unit("owned");
    owned.owners.players.insert("alice".to_owned());
    host = host.with_region(owned);
    host.select(Shape::cuboid(pos(100, 0, 100), pos(101, 1, 101)));
    let error = expect_error(&mut host, "claim another");
    assert!(error.contains("own too many regions"), "{error}");

    let mut host = TestHost::new();
    host.config.claim_only_inside_existing_regions = true;
    host.select(Shape::cuboid(pos(0, 0, 0), pos(1, 1, 1)));
    let error = expect_error(&mut host, "claim lonely");
    assert!(error.contains("only claim regions inside"), "{error}");
}

#[test]
fn claim_requires_a_player_a_cuboid_and_an_id() {
    let mut host = TestHost::console();
    let error = expect_error(&mut host, "claim home");
    assert!(error.contains("run by a player"), "{error}");

    let mut host = TestHost::new();
    host.select(
        Shape::polygon(
            vec![IVec2::new(0, 0), IVec2::new(4, 0), IVec2::new(0, 4)],
            0,
            4,
        )
        .unwrap(),
    );
    let error = expect_error(&mut host, "claim poly");
    assert!(
        error.contains("Polygons are currently not supported"),
        "{error}"
    );

    let mut host = TestHost::new().with_region(unit("taken"));
    host.select(Shape::cuboid(pos(0, 0, 0), pos(1, 1, 1)));
    let error = expect_error(&mut host, "claim taken");
    assert!(error.contains("already exists"), "{error}");
}

#[test]
fn flag_sets_joins_renders_groups_and_clears() {
    let mut host = TestHost::new().with_region(unit("spawn"));
    let lines = run(&mut host, "flag spawn greeting hello there").unwrap();
    assert!(
        text(&lines).contains("Region flag greeting set on 'spawn'"),
        "{lines:?}"
    );
    assert_eq!(
        host.region("spawn")
            .flags
            .get("greeting")
            .map(ToString::to_string),
        Some("hello there".to_owned())
    );

    run(&mut host, "flag spawn build allow -g members").unwrap();
    assert_eq!(
        host.region("spawn").group("build"),
        Some(RegionGroup::Members)
    );

    run(&mut host, "flag spawn greeting").unwrap();
    assert!(!host.region("spawn").flags.contains_key("greeting"));
}

#[test]
fn flag_warns_for_protection_overrides_and_validates_input() {
    let mut host = TestHost::new().with_region(unit("spawn"));
    let lines = run(&mut host, "flag spawn build allow").unwrap();
    assert!(text(&lines).contains("WARNING"), "{lines:?}");

    let error = expect_error(&mut host, "flag spawn no-such-flag x");
    assert!(error.contains("no flag named"), "{error}");

    let error = expect_error(&mut host, "flag spawn greeting -e hello");
    assert!(error.contains("cannot use -e(mpty)"), "{error}");

    let error = expect_error(&mut host, "flag spawn greeting hello -g sideways");
    assert!(error.contains("Unknown region group"), "{error}");

    let mut host = TestHost::new()
        .with_region(unit("spawn"))
        .deny_flag("greeting");
    let error = expect_error(&mut host, "flag spawn greeting hello");
    assert!(error.contains("Missing permission"), "{error}");
}

#[test]
fn priority_accepts_negative_numbers_and_rejects_text() {
    let mut host = TestHost::new().with_region(unit("spawn"));
    let lines = run(&mut host, "priority spawn -4").unwrap();
    assert!(text(&lines).contains("set to -4"));
    assert_eq!(host.region("spawn").priority, -4);

    let error = expect_error(&mut host, "setpriority spawn high");
    assert!(error.contains("not a whole number"), "{error}");
}

#[test]
fn parent_sets_clears_and_rejects_cycles() {
    let mut host = TestHost::new()
        .with_region(unit("a"))
        .with_region(unit("b"));
    let lines = run(&mut host, "parent a b").unwrap();
    assert!(text(&lines).contains("Inheritance set for region 'a'"));
    assert_eq!(
        host.region("a").parent.as_ref().map(RegionId::as_str),
        Some("b")
    );

    let error = expect_error(&mut host, "parent b a");
    assert!(error.contains("circular inheritance"), "{error}");

    let lines = run(&mut host, "setparent a").unwrap();
    assert!(text(&lines).contains("orphaned"));
    assert!(host.region("a").parent.is_none());
}

#[test]
fn members_and_owners_can_be_added_removed_and_cleared() {
    let mut host = TestHost::new().with_region(unit("spawn"));
    run(&mut host, "addmember spawn Bob Carol").unwrap();
    assert!(host.region("spawn").members.contains_player("bob"));
    assert!(host.region("spawn").members.contains_player("carol"));

    run(&mut host, "addowner spawn Alice").unwrap();
    assert!(host.region("spawn").owners.contains_player("alice"));

    run(&mut host, "removemember spawn bob").unwrap();
    assert!(!host.region("spawn").members.contains_player("bob"));

    run(&mut host, "removeowner spawn -a").unwrap();
    assert!(host.region("spawn").owners.players.is_empty());

    run(&mut host, "addowner spawn alice").unwrap();
    run(&mut host, "removeowner spawn -a").unwrap();
    assert!(host.region("spawn").owners.players.is_empty());

    let error = expect_error(&mut host, "removemember spawn");
    assert!(error.contains("use -a to remove all"), "{error}");
}

#[test]
fn member_commands_gate_on_permission() {
    let mut host = TestHost::new()
        .with_region(unit("spawn"))
        .allow_only(&["list"]);
    let error = expect_error(&mut host, "addmember spawn bob");
    assert!(error.contains("Missing permission"), "{error}");
    let error = expect_error(&mut host, "addowner spawn bob");
    assert!(error.contains("Missing permission"), "{error}");
    let error = expect_error(&mut host, "removeowner spawn bob");
    assert!(error.contains("Missing permission"), "{error}");
}

#[test]
fn select_uses_the_standing_region_or_an_id() {
    let mut host = TestHost::new().with_region(cuboid("spawn", pos(0, 0, 0), pos(4, 4, 4)));
    host.position = Some(pos(1, 1, 1));
    let lines = run(&mut host, "select").unwrap();
    assert!(text(&lines).contains("Region selected as cuboid"));

    let lines = run(&mut host, "sel spawn").unwrap();
    assert!(text(&lines).contains("Region selected as cuboid"));

    host.position = None;
    let error = expect_error(&mut host, "select");
    assert!(error.contains("not standing in a region"), "{error}");
}

#[test]
fn select_rejects_global_and_ambiguous_standing_regions() {
    let mut host = TestHost::new()
        .with_region(cuboid("one", pos(0, 0, 0), pos(4, 4, 4)))
        .with_region(cuboid("two", pos(1, 1, 1), pos(5, 5, 5)));
    host.position = Some(pos(2, 2, 2));
    let error = expect_error(&mut host, "select");
    assert!(error.contains("several regions"), "{error}");

    let error = expect_error(&mut host, "select __global__");
    assert!(error.contains("Invalid region ID"), "{error}");
}

#[test]
fn info_prints_the_region_and_can_select_it() {
    let mut host = TestHost::new().with_region(cuboid("spawn", pos(0, 0, 0), pos(4, 4, 4)));
    run(&mut host, "flag spawn greeting hello").unwrap();
    let lines = run(&mut host, "info spawn").unwrap();
    let reply = text(&lines);
    assert!(reply.contains("Region: spawn"), "{reply}");
    assert!(reply.contains("Type: cuboid"), "{reply}");
    assert!(reply.contains("greeting=hello"), "{reply}");
    assert!(reply.contains("Volume: 125"), "{reply}");

    run(&mut host, "info spawn -s").unwrap();
    assert_eq!(
        host.selection,
        Some(Shape::cuboid(pos(0, 0, 0), pos(4, 4, 4)))
    );
}

#[test]
fn info_falls_back_to_the_global_region_when_standing_nowhere() {
    let mut host = TestHost::new();
    host.position = Some(pos(100, 64, 100));
    let lines = run(&mut host, "info").unwrap();
    assert!(text(&lines).contains("Type: global"), "{lines:?}");
    assert!(host.manager.get("__global__").is_some());
}

#[test]
fn list_filters_by_owner_id_selection_and_page() {
    let mut host = TestHost::new();
    let mut owned = unit("alice_home");
    owned.owners.players.insert("alice".to_owned());
    let mut other = cuboid("bob_home", pos(10, 0, 10), pos(11, 1, 11));
    other.owners.players.insert("bob".to_owned());
    host = host.with_region(owned).with_region(other);

    let lines = run(&mut host, "list").unwrap();
    assert!(text(&lines).contains("alice_home"), "{lines:?}");
    assert!(text(&lines).contains("bob_home"), "{lines:?}");

    let lines = run(&mut host, "list -p alice").unwrap();
    assert!(text(&lines).contains("alice_home"), "{lines:?}");
    assert!(!text(&lines).contains("bob_home"), "{lines:?}");

    let lines = run(&mut host, "list -i bob").unwrap();
    assert!(text(&lines).contains("bob_home"), "{lines:?}");
    assert!(!text(&lines).contains("alice_home"), "{lines:?}");

    host.select(Shape::cuboid(pos(0, 0, 0), pos(1, 1, 1)));
    let lines = run(&mut host, "list -s").unwrap();
    assert!(text(&lines).contains("alice_home"), "{lines:?}");
    assert!(!text(&lines).contains("bob_home"), "{lines:?}");
}

#[test]
fn list_pages_and_excludes_the_global_region() {
    let mut host = TestHost::new().with_region(Region::global());
    for index in 0..11 {
        host = host.with_region(unit(&format!("r{index}")));
    }
    let first = text(&run(&mut host, "list").unwrap());
    assert!(first.contains("page 1/2"), "{first}");
    assert!(!first.contains("__global__"), "{first}");

    let second = text(&run(&mut host, "list 2").unwrap());
    assert!(second.contains("page 2/2"), "{second}");
    assert!(second.contains("r9"), "{second}");
}

#[test]
fn list_requires_the_permission_and_a_meaningful_page() {
    let mut host = TestHost::new().allow_only(&["define"]);
    let error = expect_error(&mut host, "list");
    assert!(error.contains("Missing permission"), "{error}");

    let mut host = TestHost::new();
    let error = expect_error(&mut host, "list nope");
    assert!(error.contains("not a page number"), "{error}");
}

#[test]
fn remove_handles_children_with_force_and_unset() {
    let mut host = TestHost::new().with_region(unit("parent"));
    let mut child = cuboid("child", pos(2, 2, 2), pos(3, 3, 3));
    child.parent = Some(RegionId::new("parent").unwrap());
    host = host.with_region(child);

    let error = expect_error(&mut host, "remove parent");
    assert!(error.contains("has child regions"), "{error}");

    let error = expect_error(&mut host, "remove parent -fu");
    assert!(error.contains("cannot use both"), "{error}");

    let lines = run(&mut host, "remove parent -u").unwrap();
    assert!(
        text(&lines).contains("Successfully removed parent"),
        "{lines:?}"
    );
    assert!(host.manager.get("child").is_some());
    assert!(host.region("child").parent.is_none());

    let mut host = TestHost::new().with_region(unit("parent"));
    let mut child = cuboid("child", pos(2, 2, 2), pos(3, 3, 3));
    child.parent = Some(RegionId::new("parent").unwrap());
    host = host.with_region(child);
    let lines = run(&mut host, "remove parent -f").unwrap();
    assert!(text(&lines).contains("parent, child"), "{lines:?}");
    assert!(host.manager.get("child").is_none());
}

#[test]
fn remove_gates_on_permission_and_existence() {
    let mut host = TestHost::new()
        .with_region(unit("spawn"))
        .allow_only(&["list"]);
    let error = expect_error(&mut host, "remove spawn");
    assert!(error.contains("Missing permission"), "{error}");

    let mut host = TestHost::new();
    let error = expect_error(&mut host, "remove nothing");
    assert!(error.contains("no region named"), "{error}");
}

#[test]
fn teleport_uses_flags_and_the_center() {
    let mut host = TestHost::new().with_region(cuboid("spawn", pos(0, 0, 0), pos(4, 4, 4)));
    run(&mut host, "flag spawn teleport 5,6,7").unwrap();
    let lines = run(&mut host, "tp spawn").unwrap();
    assert_eq!(host.teleported, Some(pos(5, 6, 7)));
    assert!(text(&lines).contains("spawn"), "{lines:?}");

    run(&mut host, "flag spawn spawn 8,9,10").unwrap();
    run(&mut host, "teleport spawn -s").unwrap();
    assert_eq!(host.teleported, Some(pos(8, 9, 10)));

    run(&mut host, "teleport spawn -c").unwrap();
    assert_eq!(host.teleported, Some(pos(2, 2, 2)));
}

#[test]
fn teleport_errors_without_a_point_or_a_player() {
    let mut host = TestHost::new().with_region(unit("spawn"));
    let error = expect_error(&mut host, "teleport spawn");
    assert!(error.contains("no teleport point"), "{error}");

    let mut host = TestHost::console();
    let error = expect_error(&mut host, "teleport -w minecraft:overworld spawn");
    assert!(error.contains("run by a player"), "{error}");
}

#[test]
fn bypass_toggles_and_gates_on_permission() {
    let mut host = TestHost::new();
    run(&mut host, "toggle-bypass").unwrap();
    assert!(host.bypass);
    run(&mut host, "bypass off").unwrap();
    assert!(!host.bypass);

    let mut host = TestHost::new().allow_only(&["list"]);
    let error = expect_error(&mut host, "bypass");
    assert!(error.contains("Missing permission"), "{error}");
}

#[test]
fn every_leaf_checks_its_permission_node() {
    let line_actions = [
        ("info spawn", "info"),
        ("select spawn", "select"),
        ("flag spawn greeting hi", "flag"),
        ("priority spawn 1", "setpriority"),
        ("parent spawn", "setparent"),
        ("teleport spawn", "teleport"),
    ];
    for (line, action) in line_actions {
        let mut host = TestHost::new()
            .with_region(unit("spawn"))
            .allow_only(&["list"]);
        let error = expect_error(&mut host, line);
        assert!(error.contains("Missing permission"), "{action}: {error}");
    }
}
