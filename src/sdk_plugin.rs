//! `sunrise-plugin-sdk` v5.0.0 plugin surface for the WorldGuard engine.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use sunrise_plugin_sdk::actor::{CommandActor, MessageSink};
use sunrise_plugin_sdk::brigadier::ArgumentType;
use sunrise_plugin_sdk::command::{ArgSpec, CommandSpec};
use sunrise_plugin_sdk::error::{SdkError, SdkResult};
use sunrise_plugin_sdk::event::{Cancellable, EventPriority};
use sunrise_plugin_sdk::events::block::{BlockBreakEvent, BlockExplodeEvent, BlockPlaceEvent};
use sunrise_plugin_sdk::events::entity::EntityDamageByEntityEvent;
use sunrise_plugin_sdk::events::player::{InteractAction, PlayerInteractEvent};
use sunrise_plugin_sdk::identity::PlayerId;
use sunrise_plugin_sdk::manager::{Plugin, PluginContext};
use sunrise_plugin_sdk::permission::PermissionProvider;
use sunrise_plugin_sdk::plugin::{ApiVersion, CommandResult, PluginMeta};
use sunrise_plugin_sdk::server::ServerContext;
use sunrise_plugin_sdk::spatial::{BlockPos as SdkBlockPos, Location as SdkLocation};

use crate::command::{CommandHost, lifecycle};
use crate::config::WorldConfig;
use crate::error::{Error, Result};
use crate::flag::{self, ParseContext, RegionGroup, State};
use crate::geom::BlockPos;
use crate::ids::{RegionId, WorldId};
use crate::index::RemovalStrategy;
use crate::manager::RegionManager;
use crate::permission::{PermissionLens, RegionPermissionModel, may_bypass, member_of};
use crate::query::ApplicableRegionSet;
use crate::region::{Region, Shape};
use crate::resolve::{PlayerSubject, build_allows};
use crate::store::{RegionStore, yaml::YamlStore};

pub const PLUGIN_NAME: &str = "sunrise-worldguard";
pub const WORLDEDIT_SOFT_DEPENDENCY: &str = "sunrise-worldedit";

const DEFAULT_WORLD: &str = "minecraft:overworld";
const BUILD_FLAG: &str = "build";
const BLOCK_BREAK_FLAG: &str = "block-break";
const BLOCK_PLACE_FLAG: &str = "block-place";
const USE_FLAG: &str = "use";
const INTERACT_FLAG: &str = "interact";
const PVP_FLAG: &str = "pvp";
const TNT_FLAG: &str = "tnt";
const OTHER_EXPLOSION_FLAG: &str = "other-explosion";
const EXPLOSION_FLAGS: [&str; 2] = [TNT_FLAG, OTHER_EXPLOSION_FLAG];

/// Shared region engine exposed to other plugins through the service registry.
#[derive(Clone, Default)]
pub struct WorldGuardService {
    state: Arc<Mutex<WorldGuardState>>,
}

impl WorldGuardService {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, WorldGuardState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The world commands operate on when no `-w` is given.
    pub fn world(&self) -> WorldId {
        self.lock().current_world()
    }

    /// Every region id in `world`, in manager order.
    pub fn region_ids(&self, world: &WorldId) -> Vec<RegionId> {
        let mut state = self.lock();
        state
            .manager(world)
            .regions()
            .into_iter()
            .map(|region| region.id.clone())
            .collect()
    }

    /// Install the selection `player` uses for `/rg define`; `None` is the console.
    pub fn set_selection(&self, player: Option<PlayerId>, world: WorldId, shape: Shape) {
        let mut state = self.lock();
        state.world = Some(world.clone());
        let selection = Selection { world, shape };
        match player {
            Some(player) => {
                state.selections.insert(player, selection);
            }
            None => state.console_selection = Some(selection),
        }
    }

    /// The selection `player` holds for `world`, if any.
    pub fn selection(&self, player: Option<PlayerId>, world: &WorldId) -> Option<Shape> {
        let state = self.lock();
        match player {
            Some(player) => state
                .selections
                .get(&player)
                .filter(|selection| &selection.world == world)
                .map(|selection| selection.shape.clone()),
            None => state
                .console_selection
                .as_ref()
                .filter(|selection| &selection.world == world)
                .map(|selection| selection.shape.clone()),
        }
    }

    /// Set whether `player` bypasses protection for this session.
    pub fn set_bypass(&self, player: PlayerId, enabled: bool) {
        let mut state = self.lock();
        if enabled {
            state.bypass.insert(player);
        } else {
            state.bypass.remove(&player);
        }
    }

    /// Whether `player` is bypassing protection for this session.
    pub fn is_bypassing(&self, player: PlayerId) -> bool {
        self.lock().bypass.contains(&player)
    }

    /// Whether `subject` may change the block at `pos`, folding BUILD with one
    /// action flag exactly as upstream's `testBuild` does.
    pub fn allows_block_change(
        &self,
        subject: &dyn PermissionLens,
        world: &WorldId,
        pos: BlockPos,
        action_flag: &str,
    ) -> bool {
        let mut state = self.lock();
        if state.bypasses(subject) || may_bypass(subject, world) {
            return true;
        }
        let member = member_of(subject);
        let player = PlayerSubject(&member);
        let manager = state.manager(world);
        let set = manager.applicable(pos);
        let build = set.query_state(Some(&player), BUILD_FLAG);
        let action = set.query_state(Some(&player), action_flag);
        build_allows(build, action)
    }

    /// Whether `subject` may interact with the block at `pos`, honouring both
    /// the `use` and `interact` flags.
    pub fn allows_interaction(
        &self,
        subject: &dyn PermissionLens,
        world: &WorldId,
        pos: BlockPos,
    ) -> bool {
        let mut state = self.lock();
        if state.bypasses(subject) || may_bypass(subject, world) {
            return true;
        }
        let member = member_of(subject);
        let player = PlayerSubject(&member);
        let set = state.manager(world).applicable(pos);
        flags_allow(&*set, Some(&player), &[USE_FLAG, INTERACT_FLAG])
    }

    /// Whether the flags in `flags` all allow `pos` with no player subject.
    pub fn allows_flags(&self, world: &WorldId, pos: BlockPos, flags: &[&str]) -> bool {
        let mut state = self.lock();
        let set = state.manager(world).applicable(pos);
        flags_allow(&*set, None, flags)
    }
}

fn flags_allow(
    set: &dyn ApplicableRegionSet,
    subject: Option<&dyn crate::query::Subject>,
    flags: &[&str],
) -> bool {
    flags
        .iter()
        .all(|flag| set.query_state(subject, flag).is_none_or(State::is_allow))
}

#[derive(Clone)]
struct Selection {
    world: WorldId,
    shape: Shape,
}

#[derive(Default)]
struct WorldGuardState {
    store: PluginStore,
    managers: BTreeMap<WorldId, RegionManager<PluginStore>>,
    loaded: HashSet<WorldId>,
    world: Option<WorldId>,
    console_selection: Option<Selection>,
    selections: HashMap<PlayerId, Selection>,
    bypass: HashSet<PlayerId>,
    told: Vec<String>,
}

impl WorldGuardState {
    fn current_world(&self) -> WorldId {
        self.world
            .clone()
            .unwrap_or_else(|| WorldId::new(DEFAULT_WORLD))
    }

    fn manager(&mut self, world: &WorldId) -> &mut RegionManager<PluginStore> {
        let store = self.store.clone();
        self.managers
            .entry(world.clone())
            .or_insert_with(|| RegionManager::new(world.clone(), store))
    }

    fn attach_store(&mut self, store: PluginStore) {
        self.store = store;
        self.managers.clear();
        self.loaded.clear();
    }

    fn load_world(&mut self, world: &WorldId) -> Result<()> {
        if self.loaded.contains(world) {
            return Ok(());
        }
        self.manager(world).load()?;
        self.loaded.insert(world.clone());
        Ok(())
    }

    fn bypasses(&self, subject: &dyn PermissionLens) -> bool {
        subject
            .unique_id()
            .is_some_and(|raw| self.bypass.contains(&PlayerId::new(raw)))
    }

    fn save_all(&mut self) -> Result<()> {
        let mut failure: Option<Error> = None;
        for manager in self.managers.values_mut() {
            if let Err(error) = manager.save_if_dirty() {
                failure.get_or_insert(error);
            }
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

/// Region store chosen at enable time: in-memory before the plugin is wired,
/// the plugin data directory afterwards.
#[derive(Clone)]
enum PluginStore {
    Memory(MemoryStore),
    Yaml(YamlStore),
}

impl Default for PluginStore {
    fn default() -> Self {
        Self::Memory(MemoryStore::default())
    }
}

impl RegionStore for PluginStore {
    fn name(&self) -> &str {
        match self {
            Self::Memory(store) => store.name(),
            Self::Yaml(store) => store.name(),
        }
    }

    fn load(&self, world: &WorldId) -> Result<Vec<Region>> {
        match self {
            Self::Memory(store) => store.load(world),
            Self::Yaml(store) => store.load(world),
        }
    }

    fn save(&self, world: &WorldId, regions: &[Region]) -> Result<()> {
        match self {
            Self::Memory(store) => store.save(world, regions),
            Self::Yaml(store) => store.save(world, regions),
        }
    }
}

/// In-memory region store used before the plugin data directory is attached.
#[derive(Clone, Default)]
struct MemoryStore {
    worlds: Arc<Mutex<BTreeMap<WorldId, Vec<Region>>>>,
}

impl MemoryStore {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<WorldId, Vec<Region>>> {
        self.worlds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl RegionStore for MemoryStore {
    fn name(&self) -> &str {
        "sunrise-worldguard:memory"
    }

    fn load(&self, world: &WorldId) -> Result<Vec<Region>> {
        Ok(self.lock().get(world).cloned().unwrap_or_default())
    }

    fn save(&self, world: &WorldId, regions: &[Region]) -> Result<()> {
        self.lock().insert(world.clone(), regions.to_vec());
        Ok(())
    }
}

/// First-party WorldGuard plugin descriptor; owns its engine state.
pub struct WorldGuardPlugin {
    meta: PluginMeta,
    service: WorldGuardService,
}

impl Default for WorldGuardPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl WorldGuardPlugin {
    pub fn new() -> Self {
        let mut meta = PluginMeta::new(PLUGIN_NAME, env!("CARGO_PKG_VERSION"))
            .with_api_version(ApiVersion::new(5, 0));
        meta.soft_depends.push(WORLDEDIT_SOFT_DEPENDENCY.to_owned());
        Self {
            meta,
            service: WorldGuardService::new(),
        }
    }

    pub fn service(&self) -> WorldGuardService {
        self.service.clone()
    }
}

impl Plugin for WorldGuardPlugin {
    fn meta(&self) -> &PluginMeta {
        &self.meta
    }

    fn on_enable(&mut self, ctx: &mut PluginContext<'_>) -> SdkResult<()> {
        let data_dir = ctx.data_dir();
        let mut worlds: Vec<WorldId> = ctx
            .server()
            .world_ids()
            .into_iter()
            .map(|world| WorldId::new(world.as_str()))
            .collect();
        let default_world = WorldId::new(DEFAULT_WORLD);
        if !worlds.contains(&default_world) {
            worlds.push(default_world);
        }

        let mut failures: Vec<String> = Vec::new();
        {
            let mut state = self.service.lock();
            state.attach_store(PluginStore::Yaml(YamlStore::new(data_dir)));
            for world in &worlds {
                if let Err(error) = state.load_world(world) {
                    failures.push(format!("{}: {error}", world.as_str()));
                }
            }
        }
        for failure in &failures {
            ctx.logger().error(
                PLUGIN_NAME,
                &format!("failed to load regions for {failure}"),
            );
        }

        ctx.register_service(Arc::new(self.service.clone()))?;

        let command_service = self.service.clone();
        let spec = CommandSpec::new("region")
            .alias("rg")
            .alias("worldguard")
            .alias("wg")
            .usage("/region <subcommand>")
            .description("Manage protected regions")
            .arg(ArgSpec::optional("arguments").with_type(ArgumentType::GreedyString));
        ctx.register_command(spec, region_command(command_service))?;

        let break_service = self.service.clone();
        ctx.subscribe_cancellable::<BlockBreakEvent>(
            EventPriority::High,
            false,
            move |event, server| {
                if event.cancelled {
                    return;
                }
                enforce(
                    &break_service,
                    server,
                    event.player,
                    &event.world,
                    event.pos,
                    BLOCK_BREAK_FLAG,
                    &mut event.cancelled,
                );
            },
        );

        let place_service = self.service.clone();
        ctx.subscribe_cancellable::<BlockPlaceEvent>(
            EventPriority::High,
            false,
            move |event, server| {
                if event.cancelled {
                    return;
                }
                enforce(
                    &place_service,
                    server,
                    event.player,
                    &event.world,
                    event.pos,
                    BLOCK_PLACE_FLAG,
                    &mut event.cancelled,
                );
            },
        );

        let interact_service = self.service.clone();
        ctx.subscribe_cancellable::<PlayerInteractEvent>(
            EventPriority::High,
            true,
            move |event, server| {
                if !matches!(
                    event.action,
                    InteractAction::RightClickBlock | InteractAction::Physical
                ) {
                    return;
                }
                let Some(clicked) = event.clicked_block else {
                    return;
                };
                let lens = event_lens(server, event.player);
                let world = WorldId::new(event.world.as_str());
                let pos = block_pos(clicked);
                if !interact_service.allows_interaction(&lens, &world, pos) {
                    event.set_cancelled(true);
                }
            },
        );

        let pvp_service = self.service.clone();
        ctx.subscribe_cancellable::<EntityDamageByEntityEvent>(
            EventPriority::High,
            true,
            move |event, server| {
                // The event carries no world of its own, so the damage location
                // stands in for both the world and the checked position.
                let Some(location) = event.source.damage_location().cloned() else {
                    return;
                };
                if !is_player_entity(server, &location.world, event.damager_id)
                    || !is_player_entity(server, &location.world, event.entity_id)
                {
                    return;
                }
                let world = WorldId::new(location.world.as_str());
                let pos = BlockPos::new(
                    location.x.floor() as i32,
                    location.y.floor() as i32,
                    location.z.floor() as i32,
                );
                if !pvp_service.allows_flags(&world, pos, &[PVP_FLAG]) {
                    event.cancelled = true;
                }
            },
        );

        let explosion_service = self.service.clone();
        ctx.subscribe_cancellable::<BlockExplodeEvent>(
            EventPriority::High,
            false,
            move |event, _server| {
                if event.cancelled {
                    return;
                }
                let world = WorldId::new(event.world.as_str());
                let pos = block_pos(event.pos);
                if !explosion_service.allows_flags(&world, pos, &EXPLOSION_FLAGS) {
                    event.cancelled = true;
                }
            },
        );

        Ok(())
    }

    fn on_disable(&mut self, _ctx: &mut PluginContext<'_>) -> SdkResult<()> {
        let mut state = self.service.lock();
        let saved = state.save_all();
        state.managers.clear();
        state.loaded.clear();
        state.world = None;
        state.console_selection = None;
        state.selections.clear();
        state.bypass.clear();
        state.told.clear();
        state.store = PluginStore::default();
        saved.map_err(|error| SdkError::PluginError(error.to_string()))
    }
}

fn block_pos(pos: SdkBlockPos) -> BlockPos {
    BlockPos::new(pos.x, pos.y, pos.z)
}

fn is_player_entity(
    server: &mut dyn ServerContext,
    world: &sunrise_plugin_sdk::identity::WorldId,
    entity: sunrise_plugin_sdk::entity::EntityId,
) -> bool {
    let mut player = false;
    server.with_world(world, &mut |view| {
        view.with_entity(entity, &mut |entity| {
            let kind = entity.kind();
            player = kind.namespace() == "minecraft" && kind.key() == "player";
        });
    });
    player
}

fn event_lens<'a>(server: &'a dyn ServerContext, player: PlayerId) -> EventLens<'a> {
    EventLens {
        player,
        name: online_name(server, player),
        permissions: server.permissions(),
    }
}

fn enforce(
    service: &WorldGuardService,
    server: &mut dyn ServerContext,
    player: PlayerId,
    world: &sunrise_plugin_sdk::identity::WorldId,
    pos: SdkBlockPos,
    action_flag: &str,
    cancelled: &mut bool,
) {
    let lens = event_lens(server, player);
    let world = WorldId::new(world.as_str());
    let pos = BlockPos::new(pos.x, pos.y, pos.z);
    if !service.allows_block_change(&lens, &world, pos, action_flag) {
        *cancelled = true;
    }
}

fn online_name(server: &dyn ServerContext, player: PlayerId) -> String {
    server
        .online_players()
        .into_iter()
        .find(|online| online.id == player)
        .map(|online| online.name)
        .unwrap_or_else(|| player.to_string())
}

struct EventLens<'a> {
    player: PlayerId,
    name: String,
    permissions: &'a dyn PermissionProvider,
}

impl PermissionLens for EventLens<'_> {
    fn has_permission(&self, node: &str) -> bool {
        self.permissions.has_permission(self.player, node)
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn unique_id(&self) -> Option<u128> {
        Some(self.player.as_u128())
    }
}

fn region_command(service: WorldGuardService) -> sunrise_plugin_sdk::command::CommandHandler {
    Box::new(move |ctx, server, sink| {
        let mut state = service.lock();
        let world = state.current_world();
        let mut host = SdkCommandHost {
            state: &mut state,
            server,
            actor: ctx.actor,
            world,
        };
        let result = lifecycle::dispatch(&ctx.args.join(" "), &mut host);
        for line in host.take_told() {
            sink.send_message(&line);
        }
        finish(result, sink)
    })
}

fn finish(result: Result<crate::command::Reply>, sink: &mut dyn MessageSink) -> CommandResult {
    match result {
        Ok(reply) => {
            for line in reply.lines {
                sink.send_message(&line);
            }
            CommandResult::Ok(None)
        }
        Err(error) => CommandResult::Error(error.to_string()),
    }
}

struct SdkCommandHost<'a> {
    state: &'a mut WorldGuardState,
    server: &'a mut dyn ServerContext,
    actor: &'a CommandActor,
    world: WorldId,
}

impl SdkCommandHost<'_> {
    fn take_told(&mut self) -> Vec<String> {
        std::mem::take(&mut self.state.told)
    }

    fn lens(&self) -> ActorLens<'_> {
        ActorLens {
            actor: self.actor,
            permissions: self.server.permissions(),
        }
    }

    fn selection_key(&self) -> Option<PlayerId> {
        self.actor.player_id()
    }

    fn save_current(&mut self) -> Result<()> {
        let world = self.world.clone();
        self.state.manager(&world).save_if_dirty()?;
        Ok(())
    }
}

struct ActorLens<'a> {
    actor: &'a CommandActor,
    permissions: &'a dyn PermissionProvider,
}

impl PermissionLens for ActorLens<'_> {
    fn has_permission(&self, node: &str) -> bool {
        self.actor.has_permission(self.permissions, node)
    }

    fn is_player(&self) -> bool {
        !self.actor.is_console()
    }

    fn name(&self) -> &str {
        self.actor.name()
    }

    fn unique_id(&self) -> Option<u128> {
        self.actor.player_id().map(PlayerId::as_u128)
    }
}

fn config() -> &'static WorldConfig {
    static CONFIG: OnceLock<WorldConfig> = OnceLock::new();
    CONFIG.get_or_init(WorldConfig::default)
}

fn flags() -> &'static [(&'static str, bool)] {
    static FLAGS: OnceLock<&'static [(&'static str, bool)]> = OnceLock::new();
    FLAGS.get_or_init(|| {
        let flags: Vec<(&'static str, bool)> =
            flag::all().iter().map(|spec| (spec.name, true)).collect();
        Box::leak(flags.into_boxed_slice())
    })
}

impl CommandHost for SdkCommandHost<'_> {
    fn world(&self) -> &WorldId {
        &self.world
    }

    fn world_exists(&self, name: &str) -> bool {
        name == self.world.as_str()
            || self
                .server
                .world_ids()
                .iter()
                .any(|world| world.as_str() == name)
    }

    fn use_world(&mut self, name: &str) -> Result<()> {
        if !self.world_exists(name) {
            return Err(Error::Usage(format!("No world named '{name}'")));
        }
        self.world = WorldId::new(name);
        self.state.load_world(&self.world)?;
        self.state.world = Some(self.world.clone());
        Ok(())
    }

    fn actor_name(&self) -> &str {
        self.actor.name()
    }

    fn actor_is_player(&self) -> bool {
        !self.actor.is_console()
    }

    fn actor_position(&self) -> Option<BlockPos> {
        let location = self.actor.location()?;
        Some(BlockPos::new(
            location.x.floor() as i32,
            location.y.floor() as i32,
            location.z.floor() as i32,
        ))
    }

    fn may(&self, action: &str, region: Option<&Region>) -> bool {
        let lens = self.lens();
        let model = RegionPermissionModel::new(&lens);
        match action {
            "define" => model.may_define(),
            "claim" => model.may_claim(),
            "list" => model.may_list(),
            "toggle-bypass" => model.may_ignore_region_protection(&self.world),
            _ => region.is_some_and(|region| match action {
                "redefine" => model.may_redefine(region),
                "remove" => model.may_delete(region),
                "setpriority" => model.may_set_priority(region),
                "setparent" => model.may_set_parent(
                    region,
                    region.parent.as_ref().and_then(|parent| {
                        self.state.managers.get(&self.world)?.get(parent.as_str())
                    }),
                ),
                "select" => model.may_select(region),
                "info" => model.may_lookup(region),
                "teleport" => model.may_teleport_to(region),
                "flag" => model.may_set_flag(region),
                _ => false,
            }),
        }
    }

    fn may_set_flag(&self, region: &Region, flag: &str, value: Option<&str>) -> bool {
        let lens = self.lens();
        let model = RegionPermissionModel::new(&lens);
        model.may_set_flag(region)
            && model.may_set_named_flag(region, flag)
            && model.may_set_flag_value(region, flag, value)
    }

    fn config(&self) -> &WorldConfig {
        config()
    }

    fn region(&self, id: &str) -> Option<&Region> {
        self.state.managers.get(&self.world)?.get(id)
    }

    fn region_ids(&self) -> Vec<RegionId> {
        self.state
            .managers
            .get(&self.world)
            .map(|manager| {
                manager
                    .regions()
                    .into_iter()
                    .map(|region| region.id.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn add_region(&mut self, region: Region) -> Result<()> {
        let world = self.world.clone();
        self.state.manager(&world).add(region)?;
        self.save_current()
    }

    fn update_region(&mut self, region: Region) -> Result<()> {
        let world = self.world.clone();
        self.state.manager(&world).add(region)?;
        self.save_current()
    }

    fn remove_region(&mut self, id: &str, unload_children: bool) -> Result<Vec<Region>> {
        let strategy = if unload_children {
            RemovalStrategy::UnremoveChildren
        } else {
            RemovalStrategy::RemoveChildren
        };
        let world = self.world.clone();
        let removed = self.state.manager(&world).remove(id, strategy)?;
        self.save_current()?;
        Ok(removed)
    }

    fn set_flag(
        &mut self,
        id: &str,
        name: &str,
        value: Option<&str>,
        group: Option<&str>,
    ) -> Result<String> {
        let spec = flag::get(name).ok_or_else(|| Error::UnknownFlag(name.to_owned()))?;
        let mut region = match self.region(id) {
            Some(region) => region.clone(),
            None if id == crate::ids::GLOBAL_REGION_ID => Region::global(),
            None => return Err(Error::UnknownRegion(RegionId::new(id)?)),
        };

        if value.is_none() && group.is_none() {
            region.flags.remove(name);
            region.groups.remove(&spec.group_name());
            return self.update_region(region).map(|()| String::new());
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
        self.update_region(region)?;
        Ok(rendered)
    }

    fn set_priority(&mut self, id: &str, priority: i32) -> Result<()> {
        let world = self.world.clone();
        self.state.manager(&world).set_priority(id, priority)?;
        self.save_current()
    }

    fn set_parent(&mut self, id: &str, parent: Option<&str>) -> Result<()> {
        let world = self.world.clone();
        self.state.manager(&world).set_parent(id, parent)?;
        self.save_current()
    }

    fn add_domains(&mut self, id: &str, owners: bool, names: &[String]) -> Result<()> {
        let world = self.world.clone();
        self.state.manager(&world).update(id, |region| {
            let domain = if owners {
                &mut region.owners
            } else {
                &mut region.members
            };
            for name in names {
                domain.players.insert(name.to_ascii_lowercase());
            }
        })?;
        self.save_current()
    }

    fn remove_domains(&mut self, id: &str, owners: bool, names: &[String]) -> Result<()> {
        let world = self.world.clone();
        self.state.manager(&world).update(id, |region| {
            let domain = if owners {
                &mut region.owners
            } else {
                &mut region.members
            };
            for name in names {
                domain.players.remove(&name.to_ascii_lowercase());
            }
        })?;
        self.save_current()
    }

    fn query_at(&self, pos: BlockPos) -> Box<dyn ApplicableRegionSet + '_> {
        match self.state.managers.get(&self.world) {
            Some(manager) => manager.applicable(pos),
            None => {
                RegionManager::new(self.world.clone(), self.state.store.clone()).applicable(pos)
            }
        }
    }

    fn selection(&self) -> Option<Shape> {
        let key = self.selection_key();
        let selection = match key {
            Some(player) => self.state.selections.get(&player),
            None => self.state.console_selection.as_ref(),
        }?;
        (selection.world == self.world).then(|| selection.shape.clone())
    }

    fn set_selection(&mut self, shape: &Shape) -> Result<()> {
        let selection = Selection {
            world: self.world.clone(),
            shape: shape.clone(),
        };
        match self.selection_key() {
            Some(player) => {
                self.state.selections.insert(player, selection);
            }
            None => self.state.console_selection = Some(selection),
        }
        Ok(())
    }

    fn teleport(&mut self, pos: BlockPos) {
        let Some(player) = self.actor.player_id() else {
            return;
        };
        let Ok(world) = sunrise_plugin_sdk::identity::WorldId::new(self.world.as_str()) else {
            return;
        };
        let location = SdkLocation::at(
            world,
            f64::from(pos.x) + 0.5,
            f64::from(pos.y),
            f64::from(pos.z) + 0.5,
        );
        self.server.with_player(player, &mut |target| {
            let _ = target.teleport(location.clone());
        });
    }

    fn bypass(&self) -> bool {
        self.actor
            .player_id()
            .is_some_and(|player| self.state.bypass.contains(&player))
    }

    fn toggle_bypass(&mut self) -> Result<bool> {
        let player = self
            .actor
            .player_id()
            .ok_or_else(|| Error::Usage("This command must be run by a player.".to_owned()))?;
        let enabled = !self.state.bypass.contains(&player);
        if enabled {
            self.state.bypass.insert(player);
        } else {
            self.state.bypass.remove(&player);
        }
        Ok(enabled)
    }

    fn load(&mut self) -> Result<()> {
        let world = self.world.clone();
        self.state.manager(&world).load()
    }

    fn save(&mut self) -> Result<()> {
        let world = self.world.clone();
        self.state.manager(&world).save()
    }

    fn flags(&self) -> &'static [(&'static str, bool)] {
        flags()
    }

    fn tell(&mut self, text: &str) {
        self.state.told.push(text.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declares_api_5_0() {
        let plugin = WorldGuardPlugin::new();
        assert_eq!(plugin.meta.api_version, Some(ApiVersion::new(5, 0)));
    }
}
