//! End-to-end lifecycle tests for `sunrise-worldguard` as an SDK 8.1.2 plugin.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use sunrise_plugin_sdk::actor::{CommandActor, VecMessageSink};
use sunrise_plugin_sdk::combat::{DamageCause, DamageSource};
use sunrise_plugin_sdk::entity::EntityId;
use sunrise_plugin_sdk::error::SdkResult;
use sunrise_plugin_sdk::event::{Cancellable, dispatch_event};
use sunrise_plugin_sdk::events::block::{
    BlockBreakEvent, BlockBurnEvent, BlockExplodeEvent, BlockFromToEvent, BlockIgniteEvent,
    BlockPlaceEvent, BlockSpreadEvent,
};
use sunrise_plugin_sdk::events::entity::{
    EntityDamageByEntityEvent, EntityDamageEvent, EntityExplodeEvent,
};
use sunrise_plugin_sdk::events::player::{InteractAction, PlayerInteractEvent};
use sunrise_plugin_sdk::identity::{PlayerId, WorldId};
use sunrise_plugin_sdk::live_host::LiveServerHost;
use sunrise_plugin_sdk::manager::{PluginManager, PluginState};
use sunrise_plugin_sdk::pdc::NamespacedKey;
use sunrise_plugin_sdk::permission::MapPermissionProvider;
use sunrise_plugin_sdk::player::MockPlayer;
use sunrise_plugin_sdk::plugin::CommandResult;
use sunrise_plugin_sdk::server::Server;
use sunrise_plugin_sdk::spatial::{BlockPos, Location};
use sunrise_plugin_sdk::world::{BlockState, MockWorld};
use sunrise_worldguard::geom::BlockPos as RegionBlockPos;
use sunrise_worldguard::ids::WorldId as RegionWorldId;
use sunrise_worldguard::region::Shape;
use sunrise_worldguard::sdk_plugin::{WorldGuardPlugin, WorldGuardService};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    path.push(format!(
        "sunrise-worldguard-{tag}-{}-{}",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("create temp dir");
    path
}

fn dispatch(
    host: &mut LiveServerHost,
    actor: &CommandActor,
    line: &str,
) -> (SdkResult<CommandResult>, Vec<String>) {
    let dispatcher = std::mem::take(host.commands_mut());
    let mut sink = VecMessageSink::new();
    let result = dispatcher.dispatch(actor, host, line, &mut sink);
    *host.commands_mut() = dispatcher;
    (result, sink.messages().to_vec())
}

fn break_event(player: PlayerId, world: &WorldId) -> BlockBreakEvent {
    BlockBreakEvent {
        pos: BlockPos::new(0, 64, 0),
        world: world.clone(),
        block: BlockState::air(),
        player,
        drop_items: true,
        exp_to_drop: 0,
        cancelled: false,
    }
}

fn spawn_region(host: &mut LiveServerHost, service: &WorldGuardService) {
    let region_world = RegionWorldId::new("minecraft:overworld");
    service.set_selection(
        None,
        region_world,
        Shape::Cuboid {
            min: RegionBlockPos::new(-10, 0, -10),
            max: RegionBlockPos::new(10, 255, 10),
        },
    );
    let actor = CommandActor::console();
    let (result, messages) = dispatch(host, &actor, "/rg define -w minecraft:overworld spawn");
    assert!(
        matches!(result, Ok(CommandResult::Ok(None))),
        "{result:?} {messages:?}"
    );
}

fn deny_flag(host: &mut LiveServerHost, flag: &str) {
    let actor = CommandActor::console();
    let (result, messages) = dispatch(
        host,
        &actor,
        &format!("/rg flag -w minecraft:overworld spawn {flag} deny"),
    );
    assert!(
        matches!(result, Ok(CommandResult::Ok(None))),
        "{messages:?}"
    );
}

fn enabled_host(world: &WorldId, data_dir: Option<&PathBuf>) -> SdkResult<LiveServerHost> {
    let mut host = LiveServerHost::new();
    let dir = data_dir.cloned().unwrap_or_else(|| temp_dir("lifecycle"));
    host.server_mut().set_data_dir(dir);
    host.server_mut()
        .set_permission_provider(Box::new(MapPermissionProvider::new()));
    host.server_mut().add_world(MockWorld::new(world.clone()));
    Ok(host)
}

#[test]
fn worldguard_plugin_boots_serves_commands_and_tears_down() -> SdkResult<()> {
    let world = WorldId::new("minecraft:overworld")?;
    let player = PlayerId::new(0x1234_5678_9abc_def0_1234_5678_9abc_def0);
    let region_world = RegionWorldId::new("minecraft:overworld");

    let mut host = enabled_host(&world, None)?;
    host.server_mut().add_player(MockPlayer::new(
        player,
        "Steve",
        Location::at(world.clone(), 0.0, 64.0, 0.0),
    ));

    let mut manager = PluginManager::new();
    manager.register(Box::new(WorldGuardPlugin::new()))?;
    let enabled = manager.enable_all(&mut host)?;
    assert_eq!(enabled, vec!["sunrise-worldguard"]);
    assert_eq!(
        manager.state("sunrise-worldguard"),
        Some(&PluginState::Enabled)
    );
    assert_eq!(host.commands().command_count(), 1);
    assert_eq!(host.event_bus().listener_count_for::<BlockBreakEvent>(), 1);
    assert_eq!(host.event_bus().listener_count_for::<BlockPlaceEvent>(), 1);
    assert_eq!(
        host.event_bus().listener_count_for::<PlayerInteractEvent>(),
        1
    );
    assert_eq!(
        host.event_bus()
            .listener_count_for::<EntityDamageByEntityEvent>(),
        1
    );
    assert_eq!(
        host.event_bus().listener_count_for::<BlockExplodeEvent>(),
        1
    );
    assert_eq!(
        host.event_bus().listener_count_for::<EntityExplodeEvent>(),
        1
    );
    assert_eq!(
        host.event_bus().listener_count_for::<BlockIgniteEvent>(),
        1
    );
    assert_eq!(
        host.event_bus().listener_count_for::<BlockBurnEvent>(),
        1
    );
    assert_eq!(
        host.event_bus().listener_count_for::<BlockSpreadEvent>(),
        1
    );
    assert_eq!(
        host.event_bus().listener_count_for::<BlockFromToEvent>(),
        1
    );
    assert_eq!(
        host.event_bus().listener_count_for::<EntityDamageEvent>(),
        1
    );
    assert!(host.services().contains::<WorldGuardService>());

    let service = host.services().require::<WorldGuardService>()?;
    assert!(service.region_ids(&region_world).is_empty());

    let actor = CommandActor::console();

    // No region covers the position, so an ordinary break is allowed.
    let mut event = break_event(player, &world);
    dispatch_event(&mut host, &mut event)?;
    assert!(!event.cancelled);

    // The group alias resolves to the real `/rg` dispatcher.
    let (result, messages) = dispatch(&mut host, &actor, "/wg help");
    assert!(matches!(result, Ok(CommandResult::Ok(None))));
    assert!(messages.iter().any(|line| line.contains("/rg define")));

    spawn_region(&mut host, &service);
    assert!(
        service
            .region_ids(&region_world)
            .iter()
            .any(|id| id.as_str() == "spawn")
    );

    deny_flag(&mut host, "build");

    // The same break is now denied by the engine-backed protection listener.
    let mut event = break_event(player, &world);
    dispatch_event(&mut host, &mut event)?;
    assert!(event.cancelled);
    assert!(!service.is_bypassing(player));

    manager.disable_all(&mut host)?;
    assert_eq!(
        manager.state("sunrise-worldguard"),
        Some(&PluginState::Disabled)
    );
    assert_eq!(host.commands().command_count(), 0);
    assert_eq!(host.event_bus().listener_count_for::<BlockBreakEvent>(), 0);
    assert_eq!(host.event_bus().listener_count_for::<BlockPlaceEvent>(), 0);
    assert_eq!(
        host.event_bus().listener_count_for::<PlayerInteractEvent>(),
        0
    );
    assert_eq!(
        host.event_bus()
            .listener_count_for::<EntityDamageByEntityEvent>(),
        0
    );
    assert_eq!(
        host.event_bus().listener_count_for::<BlockExplodeEvent>(),
        0
    );
    assert_eq!(
        host.event_bus().listener_count_for::<EntityExplodeEvent>(),
        0
    );
    assert_eq!(
        host.event_bus().listener_count_for::<BlockIgniteEvent>(),
        0
    );
    assert_eq!(
        host.event_bus().listener_count_for::<BlockBurnEvent>(),
        0
    );
    assert_eq!(
        host.event_bus().listener_count_for::<BlockSpreadEvent>(),
        0
    );
    assert_eq!(
        host.event_bus().listener_count_for::<BlockFromToEvent>(),
        0
    );
    assert_eq!(
        host.event_bus().listener_count_for::<EntityDamageEvent>(),
        0
    );
    assert!(!host.services().contains::<WorldGuardService>());
    assert!(host.folia().folia_handle().is_empty());

    // With the listener gone, the event is no longer cancelled.
    let mut event = break_event(player, &world);
    dispatch_event(&mut host, &mut event)?;
    assert!(!event.cancelled);
    Ok(())
}

#[test]
fn bypass_is_isolated_per_player() -> SdkResult<()> {
    let world = WorldId::new("minecraft:overworld")?;
    let alice = PlayerId::new(0x01);
    let bob = PlayerId::new(0x02);

    let mut host = enabled_host(&world, None)?;
    for (id, name) in [(alice, "Alice"), (bob, "Bob")] {
        host.server_mut().add_player(MockPlayer::new(
            id,
            name,
            Location::at(world.clone(), 0.0, 64.0, 0.0),
        ));
    }

    let mut manager = PluginManager::new();
    manager.register(Box::new(WorldGuardPlugin::new()))?;
    manager.enable_all(&mut host)?;
    let service = host.services().require::<WorldGuardService>()?;

    spawn_region(&mut host, &service);
    deny_flag(&mut host, "build");

    service.set_bypass(alice, true);
    assert!(service.is_bypassing(alice));
    assert!(!service.is_bypassing(bob));

    let mut alice_break = break_event(alice, &world);
    dispatch_event(&mut host, &mut alice_break)?;
    assert!(!alice_break.cancelled, "Alice toggled bypass on");

    let mut bob_break = break_event(bob, &world);
    dispatch_event(&mut host, &mut bob_break)?;
    assert!(bob_break.cancelled, "Bob never toggled bypass");

    service.set_bypass(alice, false);
    let mut alice_break = break_event(alice, &world);
    dispatch_event(&mut host, &mut alice_break)?;
    assert!(alice_break.cancelled, "Alice toggled bypass back off");

    manager.disable_all(&mut host)?;
    Ok(())
}

#[test]
fn regions_survive_a_restart() -> SdkResult<()> {
    let world = WorldId::new("minecraft:overworld")?;
    let region_world = RegionWorldId::new("minecraft:overworld");
    let data_dir = temp_dir("restart");
    let player = PlayerId::new(0x33);

    {
        let mut host = enabled_host(&world, Some(&data_dir))?;
        host.server_mut().add_player(MockPlayer::new(
            player,
            "Steve",
            Location::at(world.clone(), 0.0, 64.0, 0.0),
        ));

        let mut manager = PluginManager::new();
        manager.register(Box::new(WorldGuardPlugin::new()))?;
        manager.enable_all(&mut host)?;
        let service = host.services().require::<WorldGuardService>()?;
        spawn_region(&mut host, &service);
        deny_flag(&mut host, "build");
        manager.disable_all(&mut host)?;
    }

    let mut host = enabled_host(&world, Some(&data_dir))?;
    host.server_mut().add_player(MockPlayer::new(
        player,
        "Steve",
        Location::at(world.clone(), 0.0, 64.0, 0.0),
    ));
    let mut manager = PluginManager::new();
    manager.register(Box::new(WorldGuardPlugin::new()))?;
    manager.enable_all(&mut host)?;
    let service = host.services().require::<WorldGuardService>()?;

    assert!(
        service
            .region_ids(&region_world)
            .iter()
            .any(|id| id.as_str() == "spawn"),
        "region should be reloaded from the data directory"
    );

    let mut event = break_event(player, &world);
    dispatch_event(&mut host, &mut event)?;
    assert!(
        event.cancelled,
        "the persisted build deny flag should apply"
    );

    manager.disable_all(&mut host)?;
    let _ = std::fs::remove_dir_all(&data_dir);
    Ok(())
}

#[test]
fn pvp_flag_blocks_player_damage_only_inside_the_region() -> SdkResult<()> {
    let world = WorldId::new("minecraft:overworld")?;

    let mut host = enabled_host(&world, None)?;
    let kind = NamespacedKey::minecraft("player")?;
    let mut entities = Vec::new();
    host.server_mut().with_world(&world, &mut |view| {
        for _ in 0..2 {
            let location = Location::at(world.clone(), 0.0, 64.0, 0.0);
            if let Ok(id) = view.spawn_entity(kind.clone(), location) {
                entities.push(id);
            }
        }
    });
    assert_eq!(entities.len(), 2);

    let mut manager = PluginManager::new();
    manager.register(Box::new(WorldGuardPlugin::new()))?;
    manager.enable_all(&mut host)?;
    let service = host.services().require::<WorldGuardService>()?;
    spawn_region(&mut host, &service);
    deny_flag(&mut host, "pvp");

    let mut inside = damage_event(&world, entities[0], entities[1], 0.0, 64.0, 0.0);
    dispatch_event(&mut host, &mut inside)?;
    assert!(inside.cancelled, "pvp deny should cancel player damage");

    let mut outside = damage_event(&world, entities[0], entities[1], 40.0, 64.0, 40.0);
    dispatch_event(&mut host, &mut outside)?;
    assert!(!outside.cancelled, "outside the region pvp stays allowed");

    manager.disable_all(&mut host)?;
    Ok(())
}

fn damage_event(
    world: &WorldId,
    victim: EntityId,
    damager: EntityId,
    x: f64,
    y: f64,
    z: f64,
) -> EntityDamageByEntityEvent {
    let location = Location::at(world.clone(), x, y, z);
    EntityDamageByEntityEvent {
        entity_id: victim,
        world: world.clone(),
        pos: BlockPos::new(x.floor() as i32, y.floor() as i32, z.floor() as i32),
        damager_id: damager,
        damage: 4.0,
        final_damage: 4.0,
        cause: DamageCause::EntityAttack,
        source: DamageSource::new(
            NamespacedKey::minecraft("player_attack").expect("valid key"),
            Some(damager),
            Some(damager),
            Some(location),
        )
        .expect("valid damage source"),
        cancelled: false,
    }
}

#[test]
fn interact_and_explosion_flags_are_enforced() -> SdkResult<()> {
    let world = WorldId::new("minecraft:overworld")?;
    let player = PlayerId::new(0x55);

    let mut host = enabled_host(&world, None)?;
    host.server_mut().add_player(MockPlayer::new(
        player,
        "Steve",
        Location::at(world.clone(), 0.0, 64.0, 0.0),
    ));

    let mut manager = PluginManager::new();
    manager.register(Box::new(WorldGuardPlugin::new()))?;
    manager.enable_all(&mut host)?;
    let service = host.services().require::<WorldGuardService>()?;
    spawn_region(&mut host, &service);

    deny_flag(&mut host, "use");
    let mut interact = PlayerInteractEvent {
        player,
        world: world.clone(),
        action: InteractAction::RightClickBlock,
        hand: sunrise_plugin_sdk::entity::EquipmentSlot::Hand,
        clicked_block: Some(BlockPos::new(0, 64, 0)),
        block_face: None,
        item: None,
        use_interacted_block: sunrise_plugin_sdk::events::player::EventResult::Default,
        use_item_in_hand: sunrise_plugin_sdk::events::player::EventResult::Default,
    };
    dispatch_event(&mut host, &mut interact)?;
    assert!(
        interact.is_cancelled(),
        "use deny should cancel interaction"
    );

    deny_flag(&mut host, "tnt");
    let mut explode = BlockExplodeEvent {
        pos: BlockPos::new(0, 64, 0),
        world: world.clone(),
        block: BlockState::air(),
        affected_blocks: vec![BlockPos::new(0, 64, 0)],
        yield_ratio: 0.3,
        cancelled: false,
    };
    dispatch_event(&mut host, &mut explode)?;
    assert!(explode.cancelled, "tnt deny should cancel the explosion");

    manager.disable_all(&mut host)?;
    Ok(())
}
