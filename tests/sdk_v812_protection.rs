//! Focused protection listener coverage for the SDK 8.1.2 event surface.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use sunrise_plugin_sdk::actor::{CommandActor, VecMessageSink};
use sunrise_plugin_sdk::block_data::BlockFace;
use sunrise_plugin_sdk::combat::{DamageCause, DamageSource};
use sunrise_plugin_sdk::entity::EntityId;
use sunrise_plugin_sdk::error::SdkResult;
use sunrise_plugin_sdk::event::dispatch_event;
use sunrise_plugin_sdk::events::block::{
    BlockBurnEvent, BlockFromToEvent, BlockIgniteEvent, BlockSpreadEvent,
};
use sunrise_plugin_sdk::events::entity::{EntityDamageEvent, EntityExplodeEvent};
use sunrise_plugin_sdk::identity::{PlayerId, WorldId};
use sunrise_plugin_sdk::item::MaterialId;
use sunrise_plugin_sdk::live_host::LiveServerHost;
use sunrise_plugin_sdk::manager::PluginManager;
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

fn set_flag(host: &mut LiveServerHost, flag: &str, value: &str) {
    let actor = CommandActor::console();
    let (result, messages) = dispatch(
        host,
        &actor,
        &format!("/rg flag -w minecraft:overworld spawn {flag} {value}"),
    );
    assert!(
        matches!(result, Ok(CommandResult::Ok(None))),
        "{messages:?}"
    );
}

fn enabled_host_with_world(world: MockWorld) -> SdkResult<LiveServerHost> {
    let mut host = LiveServerHost::new();
    host.server_mut().set_data_dir(temp_dir("protection"));
    host.server_mut()
        .set_permission_provider(Box::new(MapPermissionProvider::new()));
    host.server_mut().add_world(world);
    Ok(host)
}

fn enabled_host(world: &WorldId) -> SdkResult<LiveServerHost> {
    enabled_host_with_world(MockWorld::new(world.clone()))
}

fn enable_worldguard(host: &mut LiveServerHost) -> SdkResult<WorldGuardService> {
    let mut manager = PluginManager::new();
    manager.register(Box::new(WorldGuardPlugin::new()))?;
    manager.enable_all(host)?;
    let service = host
        .services()
        .require::<WorldGuardService>()?
        .as_ref()
        .clone();
    spawn_region(host, &service);
    Ok(service)
}

fn spawn_entity(host: &mut LiveServerHost, world: &WorldId, kind: &str) -> EntityId {
    let kind = NamespacedKey::minecraft(kind).expect("valid kind");
    let mut entity = None;
    host.server_mut().with_world(world, &mut |view| {
        entity = Some(
            view.spawn_entity(kind.clone(), Location::at(world.clone(), 0.0, 64.0, 0.0))
                .expect("spawn entity"),
        );
    });
    entity.expect("world present")
}

fn player_victim_host(world: &WorldId, player: PlayerId) -> SdkResult<(LiveServerHost, EntityId)> {
    let mut mock_world = MockWorld::new(world.clone());
    mock_world.spawn_player_entity(
        player,
        NamespacedKey::minecraft("player")?,
        Location::at(world.clone(), 0.0, 64.0, 0.0),
    )?;
    let mut host = enabled_host_with_world(mock_world)?;
    host.server_mut().add_player(MockPlayer::new(
        player,
        "Steve",
        Location::at(world.clone(), 0.0, 64.0, 0.0),
    ));
    let snapshot = host
        .server()
        .mock_world(world)
        .expect("world present")
        .entities()
        .into_iter()
        .find(|entity| entity.kind.key() == "player")
        .expect("player entity");
    Ok((host, EntityId::new(snapshot.id)))
}

#[test]
fn entity_explosions_enforce_source_flags() -> SdkResult<()> {
    let world = WorldId::new("minecraft:overworld")?;
    let mut host = enabled_host(&world)?;
    let _service = enable_worldguard(&mut host)?;
    let creeper = spawn_entity(&mut host, &world, "creeper");
    let tnt = spawn_entity(&mut host, &world, "tnt");
    let zombie = spawn_entity(&mut host, &world, "zombie");

    let explosion = |entity_id, x: f64| EntityExplodeEvent {
        entity_id,
        location: Location::at(world.clone(), x, 64.0, 0.0),
        blocks: vec![BlockPos::new(0, 64, 0)],
        yield_ratio: 0.3,
        cancelled: false,
    };

    set_flag(&mut host, "creeper-explosion", "deny");
    let mut event = explosion(creeper, 0.0);
    dispatch_event(&mut host, &mut event)?;
    assert!(event.cancelled, "creeper-explosion deny cancels creepers");

    let mut outside = explosion(creeper, 40.0);
    dispatch_event(&mut host, &mut outside)?;
    assert!(
        !outside.cancelled,
        "outside the region creepers stay allowed"
    );

    set_flag(&mut host, "creeper-explosion", "allow");
    let mut event = explosion(creeper, 0.0);
    dispatch_event(&mut host, &mut event)?;
    assert!(!event.cancelled, "creeper-explosion allow permits creepers");

    set_flag(&mut host, "tnt", "deny");
    let mut event = explosion(tnt, 0.0);
    dispatch_event(&mut host, &mut event)?;
    assert!(event.cancelled, "tnt deny cancels TNT explosions");

    set_flag(&mut host, "tnt", "allow");
    let mut event = explosion(tnt, 0.0);
    dispatch_event(&mut host, &mut event)?;
    assert!(!event.cancelled, "tnt allow permits TNT explosions");

    set_flag(&mut host, "other-explosion", "deny");
    let mut event = explosion(zombie, 0.0);
    dispatch_event(&mut host, &mut event)?;
    assert!(
        event.cancelled,
        "other-explosion deny cancels remaining explosions"
    );

    set_flag(&mut host, "other-explosion", "allow");
    let mut event = explosion(zombie, 0.0);
    dispatch_event(&mut host, &mut event)?;
    assert!(
        !event.cancelled,
        "other-explosion allow permits remaining explosions"
    );

    Ok(())
}

#[test]
fn fire_events_enforce_lighter_fire_spread_and_lava_fire() -> SdkResult<()> {
    let world = WorldId::new("minecraft:overworld")?;
    let player = PlayerId::new(0x77);
    let (mut host, player_entity) = player_victim_host(&world, player)?;
    let _service = enable_worldguard(&mut host)?;
    set_flag(&mut host, "build", "allow");

    let player_ignite = |igniting_entity| BlockIgniteEvent {
        pos: BlockPos::new(0, 64, 0),
        world: world.clone(),
        block: BlockState::new(MaterialId::minecraft("fire").expect("fire")),
        igniting_block: None,
        igniting_entity: Some(igniting_entity),
        cancelled: false,
    };

    set_flag(&mut host, "lighter", "deny");
    let mut event = player_ignite(player_entity);
    dispatch_event(&mut host, &mut event)?;
    assert!(event.cancelled, "lighter deny cancels player ignition");

    set_flag(&mut host, "lighter", "allow");
    let mut event = player_ignite(player_entity);
    dispatch_event(&mut host, &mut event)?;
    assert!(!event.cancelled, "lighter allow permits player ignition");

    host.server_mut().with_world(&world, &mut |view| {
        view.set_block(
            BlockPos::new(0, 63, 0),
            BlockState::new(MaterialId::minecraft("lava").expect("lava")),
        )
        .expect("set lava");
    });
    let lava_ignite = || BlockIgniteEvent {
        pos: BlockPos::new(0, 64, 0),
        world: world.clone(),
        block: BlockState::new(MaterialId::minecraft("fire").expect("fire")),
        igniting_block: Some(BlockPos::new(0, 63, 0)),
        igniting_entity: None,
        cancelled: false,
    };

    set_flag(&mut host, "lava-fire", "deny");
    let mut event = lava_ignite();
    dispatch_event(&mut host, &mut event)?;
    assert!(event.cancelled, "lava-fire deny cancels lava ignition");

    set_flag(&mut host, "lava-fire", "allow");
    let mut event = lava_ignite();
    dispatch_event(&mut host, &mut event)?;
    assert!(!event.cancelled, "lava-fire allow permits lava ignition");

    let burn = || BlockBurnEvent {
        pos: BlockPos::new(0, 64, 0),
        world: world.clone(),
        block: BlockState::air(),
        igniting_block: Some(BlockPos::new(0, 63, 0)),
        cancelled: false,
    };
    let spread = || BlockSpreadEvent {
        source: BlockPos::new(1, 64, 0),
        pos: BlockPos::new(0, 64, 0),
        world: world.clone(),
        new_state: BlockState::new(MaterialId::minecraft("fire").expect("fire")),
        cancelled: false,
    };

    set_flag(&mut host, "fire-spread", "deny");
    let mut event = burn();
    dispatch_event(&mut host, &mut event)?;
    assert!(event.cancelled, "fire-spread deny cancels block burning");

    let mut event = spread();
    dispatch_event(&mut host, &mut event)?;
    assert!(event.cancelled, "fire-spread deny cancels fire spread");

    set_flag(&mut host, "fire-spread", "allow");
    let mut event = burn();
    dispatch_event(&mut host, &mut event)?;
    assert!(!event.cancelled, "fire-spread allow permits block burning");

    let mut event = spread();
    dispatch_event(&mut host, &mut event)?;
    assert!(!event.cancelled, "fire-spread allow permits fire spread");

    Ok(())
}

#[test]
fn liquid_flow_events_enforce_water_and_lava_flow() -> SdkResult<()> {
    let world = WorldId::new("minecraft:overworld")?;
    let mut host = enabled_host(&world)?;
    let _service = enable_worldguard(&mut host)?;

    let flow = |material: &str, x: i32| BlockFromToEvent {
        from: BlockPos::new(x, 64, 0),
        to: BlockPos::new(x + 1, 64, 0),
        world: world.clone(),
        block: BlockState::new(MaterialId::minecraft(material).expect("material")),
        face: BlockFace::East,
        cancelled: false,
    };

    set_flag(&mut host, "water-flow", "deny");
    let mut event = flow("water", 0);
    dispatch_event(&mut host, &mut event)?;
    assert!(event.cancelled, "water-flow deny cancels water flow");

    let mut outside = flow("water", 40);
    dispatch_event(&mut host, &mut outside)?;
    assert!(!outside.cancelled, "water-flow allows flow outside");

    set_flag(&mut host, "water-flow", "allow");
    let mut event = flow("water", 0);
    dispatch_event(&mut host, &mut event)?;
    assert!(!event.cancelled, "water-flow allow permits water flow");

    set_flag(&mut host, "lava-flow", "deny");
    let mut event = flow("lava", 0);
    dispatch_event(&mut host, &mut event)?;
    assert!(event.cancelled, "lava-flow deny cancels lava flow");

    set_flag(&mut host, "lava-flow", "allow");
    let mut event = flow("lava", 0);
    dispatch_event(&mut host, &mut event)?;
    assert!(!event.cancelled, "lava-flow allow permits lava flow");

    Ok(())
}

#[test]
fn entity_damage_enforces_invincible_and_mob_damage() -> SdkResult<()> {
    let world = WorldId::new("minecraft:overworld")?;
    let player = PlayerId::new(0x99);
    let (mut host, victim) = player_victim_host(&world, player)?;
    let _service = enable_worldguard(&mut host)?;
    let zombie = spawn_entity(&mut host, &world, "zombie");

    let damage =
        |attacker: Option<EntityId>, x: f64, cause: DamageCause| -> SdkResult<EntityDamageEvent> {
            let location = Location::at(world.clone(), x, 64.0, 0.0);
            let source = DamageSource::new(
                NamespacedKey::minecraft(match attacker {
                    Some(_) => "mob_attack",
                    None => "fall",
                })?,
                attacker,
                attacker,
                Some(location),
            )?;
            Ok(EntityDamageEvent {
                entity_id: victim,
                world: world.clone(),
                pos: BlockPos::new(x.floor() as i32, 64, 0),
                damage: 5.0,
                final_damage: 5.0,
                cause,
                source,
                cancelled: false,
            })
        };

    set_flag(&mut host, "invincible", "allow");
    let mut event = damage(None, 0.0, DamageCause::Fall)?;
    dispatch_event(&mut host, &mut event)?;
    assert!(event.cancelled, "invincible allow cancels player damage");

    let mut outside = damage(None, 40.0, DamageCause::Fall)?;
    dispatch_event(&mut host, &mut outside)?;
    assert!(
        !outside.cancelled,
        "invincible allow lets outside damage through"
    );

    set_flag(&mut host, "invincible", "deny");
    let mut event = damage(None, 0.0, DamageCause::Fall)?;
    dispatch_event(&mut host, &mut event)?;
    assert!(!event.cancelled, "invincible deny permits player damage");

    set_flag(&mut host, "mob-damage", "deny");
    let mut event = damage(Some(zombie), 0.0, DamageCause::EntityAttack)?;
    dispatch_event(&mut host, &mut event)?;
    assert!(event.cancelled, "mob-damage deny cancels mob damage");

    let mut player_attack = damage(Some(victim), 0.0, DamageCause::EntityAttack)?;
    dispatch_event(&mut host, &mut player_attack)?;
    assert!(
        !player_attack.cancelled,
        "mob-damage deny leaves player attackers to the pvp flag"
    );

    set_flag(&mut host, "mob-damage", "allow");
    let mut event = damage(Some(zombie), 0.0, DamageCause::EntityAttack)?;
    dispatch_event(&mut host, &mut event)?;
    assert!(!event.cancelled, "mob-damage allow permits mob damage");

    Ok(())
}
