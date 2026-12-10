//! End-to-end lifecycle test for `sunrise-worldguard` as an SDK v3.3.0 plugin.

use sunrise_plugin_sdk::actor::{CommandActor, VecMessageSink};
use sunrise_plugin_sdk::error::SdkResult;
use sunrise_plugin_sdk::event::dispatch_event;
use sunrise_plugin_sdk::events::block::{BlockBreakEvent, BlockPlaceEvent};
use sunrise_plugin_sdk::identity::{PlayerId, WorldId};
use sunrise_plugin_sdk::live_host::LiveServerHost;
use sunrise_plugin_sdk::manager::{PluginManager, PluginState};
use sunrise_plugin_sdk::permission::MapPermissionProvider;
use sunrise_plugin_sdk::player::MockPlayer;
use sunrise_plugin_sdk::plugin::CommandResult;
use sunrise_plugin_sdk::spatial::{BlockPos, Location};
use sunrise_plugin_sdk::world::BlockState;
use sunrise_worldguard::geom::BlockPos as RegionBlockPos;
use sunrise_worldguard::ids::WorldId as RegionWorldId;
use sunrise_worldguard::region::Shape;
use sunrise_worldguard::sdk_plugin::{WorldGuardPlugin, WorldGuardService};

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

#[test]
fn worldguard_plugin_boots_serves_commands_and_tears_down() -> SdkResult<()> {
    let world = WorldId::new("minecraft:overworld")?;
    let player = PlayerId::new(0x1234_5678_9abc_def0_1234_5678_9abc_def0);
    let region_world = RegionWorldId::new("minecraft:overworld");

    let mut host = LiveServerHost::new();
    host.server_mut()
        .set_permission_provider(Box::new(MapPermissionProvider::new()));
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

    service.set_selection(
        region_world.clone(),
        Shape::Cuboid {
            min: RegionBlockPos::new(-10, 0, -10),
            max: RegionBlockPos::new(10, 255, 10),
        },
    );

    let (result, messages) = dispatch(&mut host, &actor, "/rg define -w minecraft:overworld spawn");
    assert!(
        matches!(result, Ok(CommandResult::Ok(None))),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|line| line.contains("A new region has been made")),
        "{messages:?}"
    );
    assert!(
        service
            .region_ids(&region_world)
            .iter()
            .any(|id| id.as_str() == "spawn")
    );

    let (result, messages) = dispatch(
        &mut host,
        &actor,
        "/rg flag -w minecraft:overworld spawn build deny",
    );
    assert!(
        matches!(result, Ok(CommandResult::Ok(None))),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|line| line.contains("build")),
        "{messages:?}"
    );

    // The same break is now denied by the engine-backed protection listener.
    let mut event = break_event(player, &world);
    dispatch_event(&mut host, &mut event)?;
    assert!(event.cancelled);

    manager.disable_all(&mut host)?;
    assert_eq!(
        manager.state("sunrise-worldguard"),
        Some(&PluginState::Disabled)
    );
    assert_eq!(host.commands().command_count(), 0);
    assert_eq!(host.event_bus().listener_count_for::<BlockBreakEvent>(), 0);
    assert_eq!(host.event_bus().listener_count_for::<BlockPlaceEvent>(), 0);
    assert!(!host.services().contains::<WorldGuardService>());
    assert!(host.folia().folia_handle().is_empty());

    // With the listener gone, the event is no longer cancelled.
    let mut event = break_event(player, &world);
    dispatch_event(&mut host, &mut event)?;
    assert!(!event.cancelled);
    Ok(())
}
