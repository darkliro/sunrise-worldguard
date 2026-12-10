//! `sunrise-plugin-sdk` v3.3.0 plugin surface for the WorldGuard engine.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use sunrise_plugin_sdk::actor::{CommandActor, MessageSink};
use sunrise_plugin_sdk::brigadier::ArgumentType;
use sunrise_plugin_sdk::command::{ArgSpec, CommandSpec};
use sunrise_plugin_sdk::error::SdkResult;
use sunrise_plugin_sdk::event::EventPriority;
use sunrise_plugin_sdk::events::block::{BlockBreakEvent, BlockPlaceEvent};
use sunrise_plugin_sdk::identity::PlayerId;
use sunrise_plugin_sdk::manager::{Plugin, PluginContext};
use sunrise_plugin_sdk::permission::PermissionProvider;
use sunrise_plugin_sdk::plugin::{CommandResult, PluginMeta};
use sunrise_plugin_sdk::server::ServerContext;
use sunrise_plugin_sdk::spatial::{BlockPos as SdkBlockPos, Location as SdkLocation};

use crate::command::{CommandHost, lifecycle};
use crate::config::WorldConfig;
use crate::error::{Error, Result};
use crate::flag::{self, ParseContext, RegionGroup};
use crate::geom::BlockPos;
use crate::ids::{RegionId, WorldId};
use crate::index::RemovalStrategy;
use crate::manager::RegionManager;
use crate::permission::{PermissionLens, RegionPermissionModel, may_bypass, member_of};
use crate::query::ApplicableRegionSet;
use crate::region::{Region, Shape};
use crate::resolve::{PlayerSubject, build_allows};
use crate::store::RegionStore;

pub const PLUGIN_NAME: &str = "sunrise-worldguard";
pub const WORLDEDIT_SOFT_DEPENDENCY: &str = "sunrise-worldedit";

const DEFAULT_WORLD: &str = "minecraft:overworld";
const BUILD_FLAG: &str = "build";
const BLOCK_BREAK_FLAG: &str = "block-break";
const BLOCK_PLACE_FLAG: &str = "block-place";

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

    /// Install the sender's WorldEdit selection for `world`.
    pub fn set_selection(&self, world: WorldId, shape: Shape) {
        let mut state = self.lock();
        state.world = Some(world);
        state.selection = Some(shape);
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
        if state.bypass || may_bypass(subject, world) {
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
}

#[derive(Default)]
struct WorldGuardState {
    store: MemoryStore,
    managers: BTreeMap<WorldId, RegionManager<MemoryStore>>,
    world: Option<WorldId>,
    selection: Option<Shape>,
    bypass: bool,
    told: Vec<String>,
}

impl WorldGuardState {
    fn current_world(&self) -> WorldId {
        self.world
            .clone()
            .unwrap_or_else(|| WorldId::new(DEFAULT_WORLD))
    }

    fn manager(&mut self, world: &WorldId) -> &mut RegionManager<MemoryStore> {
        let store = self.store.clone();
        self.managers
            .entry(world.clone())
            .or_insert_with(|| RegionManager::new(world.clone(), store))
    }
}

/// In-memory region store; persistence is the game side's responsibility.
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
        let mut meta = PluginMeta::new(PLUGIN_NAME, env!("CARGO_PKG_VERSION"));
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

        Ok(())
    }

    fn on_disable(&mut self, _ctx: &mut PluginContext<'_>) -> SdkResult<()> {
        let mut state = self.service.lock();
        state.managers.clear();
        state.world = None;
        state.selection = None;
        state.bypass = false;
        state.told.clear();
        state.store = MemoryStore::default();
        Ok(())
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
    let name = online_name(server, player);
    let lens = EventLens {
        player,
        name,
        permissions: server.permissions(),
    };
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
        self.state.manager(&self.world);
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
        self.state.manager(&world).add(region)
    }

    fn update_region(&mut self, region: Region) -> Result<()> {
        let world = self.world.clone();
        self.state.manager(&world).add(region)
    }

    fn remove_region(&mut self, id: &str, unload_children: bool) -> Result<Vec<Region>> {
        let strategy = if unload_children {
            RemovalStrategy::UnremoveChildren
        } else {
            RemovalStrategy::RemoveChildren
        };
        let world = self.world.clone();
        self.state.manager(&world).remove(id, strategy)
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
        self.state.manager(&world).set_priority(id, priority)
    }

    fn set_parent(&mut self, id: &str, parent: Option<&str>) -> Result<()> {
        let world = self.world.clone();
        self.state.manager(&world).set_parent(id, parent)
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
        })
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
        })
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
        self.state.selection.clone()
    }

    fn set_selection(&mut self, shape: &Shape) -> Result<()> {
        self.state.selection = Some(shape.clone());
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
        self.state.bypass
    }

    fn toggle_bypass(&mut self) -> Result<bool> {
        self.state.bypass = !self.state.bypass;
        Ok(self.state.bypass)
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
