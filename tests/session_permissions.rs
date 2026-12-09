//! Session engine, the fourteen default handlers, and the permission model.
//!
//! The tests are data-driven in the style of the other lane files: a fake
//! region source answers per position, a fake player records what the handlers
//! changed, and a manual clock keeps the two-second bypass cache and the tile
//! timers deterministic.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sunrise_worldguard::domain::Member;
use sunrise_worldguard::flag::state::{FlagValue, State};
use sunrise_worldguard::geom::BlockPos;
use sunrise_worldguard::ids::{RegionId, WorldId};
use sunrise_worldguard::permission::{
    PermissionLens, RegionPermissionModel, bypass_node, may_bypass, pattern_nodes, region_contexts,
    sanitise_flag_value,
};
use sunrise_worldguard::query::ApplicableRegionSet;
use sunrise_worldguard::query_impl::RegionResultSet;
use sunrise_worldguard::region::{Region, Shape};
use sunrise_worldguard::session::{
    BYPASS_CACHE_LIFETIME, Clock, GameMode, MoveType, Player, Position, RUN_DELAY, RegionSource,
    SESSION_LIFETIME, Session, SessionManager, Weather,
};

fn pos(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn overworld() -> WorldId {
    WorldId::new("minecraft:overworld")
}

fn at(x: i32, z: i32) -> Position {
    Position::new(overworld(), pos(x, 64, z))
}

fn region(id: &str, flags: &[(&str, FlagValue)]) -> Region {
    let id = RegionId::new(id).unwrap();
    let mut region = Region::new(id, Shape::cuboid(pos(0, 0, 0), pos(16, 128, 16)));
    for (name, value) in flags {
        region.flags.insert((*name).to_owned(), value.clone());
    }
    region
}

#[derive(Default)]
struct TestSource {
    by_pos: HashMap<BlockPos, Vec<Region>>,
}

impl TestSource {
    fn with(mut self, position: Position, regions: Vec<Region>) -> Self {
        self.by_pos.insert(position.pos, regions);
        self
    }
}

impl RegionSource for TestSource {
    fn applicable(&self, _world: &WorldId, pos: BlockPos) -> Box<dyn ApplicableRegionSet> {
        let regions = self.by_pos.get(&pos).cloned().unwrap_or_default();
        Box::new(RegionResultSet::new(regions, None))
    }
}

struct TestPlayer {
    id: u128,
    name: String,
    position: Position,
    member: Member,
    health: f64,
    max_health: f64,
    food: i32,
    saturation: f32,
    game_mode: GameMode,
    time_relative: bool,
    time_offset: i64,
    weather: Option<Weather>,
    chats: Vec<String>,
    titles: Vec<String>,
    notifications: Vec<String>,
}

impl TestPlayer {
    fn new(position: Position) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed) as u128;
        let name = String::from("Alice");
        let member = Member::named(&name).with_unique_id(id);
        Self {
            id,
            name,
            position,
            member,
            health: 10.0,
            max_health: 20.0,
            food: 10,
            saturation: 0.0,
            game_mode: GameMode::Survival,
            time_relative: true,
            time_offset: 100,
            weather: Some(Weather::Clear),
            chats: Vec::new(),
            titles: Vec::new(),
            notifications: Vec::new(),
        }
    }
}

impl Player for TestPlayer {
    fn id(&self) -> u128 {
        self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn position(&self) -> Position {
        self.position.clone()
    }

    fn member(&self) -> Member {
        self.member.clone()
    }

    fn health(&self) -> f64 {
        self.health
    }

    fn max_health(&self) -> f64 {
        self.max_health
    }

    fn set_health(&mut self, health: f64) {
        self.health = health.clamp(0.0, self.max_health);
    }

    fn food_level(&self) -> i32 {
        self.food
    }

    fn set_food_level(&mut self, food: i32) {
        self.food = food.clamp(0, 20);
    }

    fn saturation(&self) -> f32 {
        self.saturation
    }

    fn set_saturation(&mut self, saturation: f32) {
        self.saturation = saturation;
    }

    fn game_mode(&self) -> GameMode {
        self.game_mode
    }

    fn set_game_mode(&mut self, mode: GameMode) {
        self.game_mode = mode;
    }

    fn is_player_time_relative(&self) -> bool {
        self.time_relative
    }

    fn player_time_offset(&self) -> i64 {
        self.time_offset
    }

    fn set_player_time(&mut self, time: i64, relative: bool) {
        self.time_offset = time;
        self.time_relative = relative;
    }

    fn player_weather(&self) -> Option<Weather> {
        self.weather
    }

    fn set_player_weather(&mut self, weather: Weather) {
        self.weather = Some(weather);
    }

    fn reset_player_weather(&mut self) {
        self.weather = None;
    }

    fn send_chat(&mut self, message: &str) {
        self.chats.push(message.to_owned());
    }

    fn send_title(&mut self, message: &str) {
        self.titles.push(message.to_owned());
    }

    fn notify(&mut self, message: &str) {
        self.notifications.push(message.to_owned());
    }
}

#[derive(Default)]
struct TestPermissions {
    nodes: BTreeSet<String>,
    player: bool,
    name: String,
    uid: Option<u128>,
    groups: Vec<String>,
}

impl TestPermissions {
    fn player(name: &str, uid: u128) -> Self {
        Self {
            player: true,
            name: name.to_owned(),
            uid: Some(uid),
            ..Self::default()
        }
    }

    fn console() -> Self {
        Self {
            player: false,
            name: String::from("CONSOLE"),
            ..Self::default()
        }
    }

    fn allowing(mut self, node: &str) -> Self {
        self.nodes.insert(node.to_owned());
        self
    }
}

impl PermissionLens for TestPermissions {
    fn has_permission(&self, node: &str) -> bool {
        self.nodes.contains(node)
    }

    fn is_player(&self) -> bool {
        self.player
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn unique_id(&self) -> Option<u128> {
        self.uid
    }

    fn groups(&self) -> Vec<String> {
        self.groups.clone()
    }
}

struct CountingPermissions {
    inner: TestPermissions,
    checks: Mutex<usize>,
}

impl CountingPermissions {
    fn new(inner: TestPermissions) -> Self {
        Self {
            inner,
            checks: Mutex::new(0),
        }
    }

    fn checks(&self) -> usize {
        *self.checks.lock().unwrap()
    }
}

impl PermissionLens for CountingPermissions {
    fn has_permission(&self, node: &str) -> bool {
        *self.checks.lock().unwrap() += 1;
        self.inner.has_permission(node)
    }

    fn is_player(&self) -> bool {
        self.inner.is_player()
    }

    fn name(&self) -> &str {
        self.inner.name()
    }

    fn unique_id(&self) -> Option<u128> {
        self.inner.unique_id()
    }

    fn groups(&self) -> Vec<String> {
        self.inner.groups()
    }
}

#[derive(Clone)]
struct ManualClock {
    now: Arc<Mutex<Instant>>,
}

impl ManualClock {
    fn new() -> Self {
        Self {
            now: Arc::new(Mutex::new(Instant::now())),
        }
    }

    fn advance(&self, duration: Duration) {
        *self.now.lock().unwrap() += duration;
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Instant {
        *self.now.lock().unwrap()
    }
}

#[test]
fn default_handlers_are_registered_in_upstream_order() {
    let session = Session::new();
    assert_eq!(
        session.handler_names(),
        vec![
            "HealFlag",
            "FeedFlag",
            "NotifyEntryFlag",
            "NotifyExitFlag",
            "EntryFlag",
            "ExitFlag",
            "FarewellFlag",
            "GreetingFlag",
            "GameModeFlag",
            "InvincibilityFlag",
            "TimeLockFlag",
            "WeatherLockFlag",
            "GodMode",
            "WaterBreathing",
        ]
    );
    assert_eq!(RUN_DELAY, 20);
    assert_eq!(SESSION_LIFETIME, Duration::from_secs(600));
    assert_eq!(BYPASS_CACHE_LIFETIME, Duration::from_secs(2));
}

#[test]
fn move_types_carry_cancellable_and_teleport_meaning() {
    let cancellable = [
        MoveType::Embark,
        MoveType::Move,
        MoveType::Glide,
        MoveType::Swim,
        MoveType::Teleport,
        MoveType::Ride,
        MoveType::OtherCancellable,
    ];
    for move_type in cancellable {
        assert!(move_type.is_cancellable(), "{move_type:?}");
    }
    assert!(!MoveType::Respawn.is_cancellable());
    assert!(!MoveType::OtherNonCancellable.is_cancellable());
    assert!(MoveType::Teleport.is_teleport());
    assert!(MoveType::Respawn.is_teleport());
    assert!(!MoveType::Move.is_teleport());
}

#[test]
fn entry_denies_cancellable_movement_and_throttles_the_message() {
    let clock = ManualClock::new();
    let mut manager = SessionManager::with_clock(Box::new(clock.clone()));
    let source = TestSource::default().with(
        at(1, 0),
        vec![region(
            "spawn",
            &[
                ("entry", FlagValue::State(State::Deny)),
                (
                    "entry-deny-message",
                    FlagValue::Text(String::from("No entry")),
                ),
            ],
        )],
    );
    let permissions = TestPermissions::player("Alice", 1);
    let mut player = TestPlayer::new(at(0, 0));
    manager.tick(&mut player, &source, &permissions);

    let denied = manager.test_move_to(&mut player, &source, at(1, 0), MoveType::Move, &permissions);
    assert_eq!(denied, Some(at(0, 0)));
    assert_eq!(player.chats, vec!["No entry"]);
    assert_eq!(player.position, at(0, 0));

    manager.test_move_to(&mut player, &source, at(1, 0), MoveType::Move, &permissions);
    assert_eq!(player.chats, vec!["No entry"], "message is throttled");

    clock.advance(Duration::from_secs(3));
    manager.test_move_to(&mut player, &source, at(1, 0), MoveType::Move, &permissions);
    assert_eq!(player.chats, vec!["No entry", "No entry"]);
}

#[test]
fn entry_ignores_non_cancellable_movement_and_bypass() {
    let clock = ManualClock::new();
    let mut manager = SessionManager::with_clock(Box::new(clock));
    let source = TestSource::default().with(
        at(1, 0),
        vec![region("spawn", &[("entry", FlagValue::State(State::Deny))])],
    );
    let permissions = TestPermissions::player("Alice", 1).allowing(&bypass_node(&overworld()));
    let mut player = TestPlayer::new(at(0, 0));
    manager.tick(&mut player, &source, &permissions);

    assert_eq!(
        manager.test_move_to(
            &mut player,
            &source,
            at(1, 0),
            MoveType::OtherNonCancellable,
            &permissions
        ),
        None
    );

    let mut bypassing = TestPlayer::new(at(2, 0));
    manager.tick(&mut bypassing, &source, &permissions);
    assert_eq!(
        manager.test_move_to(
            &mut bypassing,
            &source,
            at(1, 0),
            MoveType::Move,
            &permissions
        ),
        None
    );
}

#[test]
fn exit_denies_movement_but_honours_teleport_and_override() {
    let clock = ManualClock::new();
    let mut manager = SessionManager::with_clock(Box::new(clock));
    let source = TestSource::default().with(
        at(1, 0),
        vec![region(
            "spawn",
            &[
                ("exit", FlagValue::State(State::Deny)),
                ("exit-via-teleport", FlagValue::State(State::Allow)),
                (
                    "exit-deny-message",
                    FlagValue::Text(String::from("No exit")),
                ),
            ],
        )],
    );
    let permissions = TestPermissions::player("Alice", 1);

    let mut walker = TestPlayer::new(at(1, 0));
    manager.tick(&mut walker, &source, &permissions);
    assert_eq!(
        manager.test_move_to(&mut walker, &source, at(0, 0), MoveType::Move, &permissions),
        Some(at(1, 0))
    );
    assert_eq!(walker.chats, vec!["No exit"]);

    let mut teleporter = TestPlayer::new(at(1, 0));
    manager.tick(&mut teleporter, &source, &permissions);
    assert_eq!(
        manager.test_move_to(
            &mut teleporter,
            &source,
            at(0, 0),
            MoveType::Teleport,
            &permissions
        ),
        None
    );

    let override_source = TestSource::default()
        .with(
            at(1, 0),
            vec![region("spawn", &[("exit", FlagValue::State(State::Deny))])],
        )
        .with(
            at(0, 0),
            vec![region("road", &[("exit-override", FlagValue::Bool(true))])],
        );
    let mut overridden = TestPlayer::new(at(1, 0));
    manager.tick(&mut overridden, &override_source, &permissions);
    assert_eq!(
        manager.test_move_to(
            &mut overridden,
            &override_source,
            at(0, 0),
            MoveType::Move,
            &permissions
        ),
        None
    );
}

#[test]
fn greeting_and_farewell_follow_the_message_stacks() {
    let clock = ManualClock::new();
    let mut manager = SessionManager::with_clock(Box::new(clock));
    let source = TestSource::default().with(
        at(1, 0),
        vec![region(
            "spawn",
            &[
                ("greeting", FlagValue::Text(String::from("Hello"))),
                ("farewell", FlagValue::Text(String::from("Bye"))),
                ("greeting-title", FlagValue::Text(String::from("Welcome"))),
                ("farewell-title", FlagValue::Text(String::from("Leaving"))),
            ],
        )],
    );
    let permissions = TestPermissions::player("Alice", 1);
    let mut player = TestPlayer::new(at(0, 0));
    manager.tick(&mut player, &source, &permissions);

    manager.test_move_to(&mut player, &source, at(1, 0), MoveType::Move, &permissions);
    assert_eq!(player.chats, vec!["Hello"]);
    assert_eq!(player.titles, vec!["Welcome"]);

    manager.test_move_to(&mut player, &source, at(2, 0), MoveType::Move, &permissions);
    assert_eq!(player.chats, vec!["Hello", "Bye"]);
    assert_eq!(player.titles, vec!["Welcome", "Leaving"]);

    manager.test_move_to(&mut player, &source, at(1, 0), MoveType::Move, &permissions);
    assert_eq!(player.chats, vec!["Hello", "Bye", "Hello"]);
}

#[test]
fn heal_and_feed_respect_amount_delay_and_caps() {
    let clock = ManualClock::new();
    let mut manager = SessionManager::with_clock(Box::new(clock));
    let source = TestSource::default().with(
        at(0, 0),
        vec![region(
            "spawn",
            &[
                ("heal-amount", FlagValue::Int(2)),
                ("heal-delay", FlagValue::Int(0)),
                ("heal-max-health", FlagValue::float(20.0)),
                ("feed-amount", FlagValue::Int(3)),
                ("feed-delay", FlagValue::Int(0)),
                ("feed-max-hunger", FlagValue::Int(20)),
            ],
        )],
    );
    let permissions = TestPermissions::player("Alice", 1);
    let mut player = TestPlayer::new(at(0, 0));
    player.health = 10.0;
    player.food = 10;
    manager.tick(&mut player, &source, &permissions);
    assert_eq!(player.health, 20.0);
    assert_eq!(player.food, 20);
    assert_eq!(player.saturation, 20.0);
}

#[test]
fn negative_heal_and_feed_do_not_touch_invincible_players() {
    let clock = ManualClock::new();
    let mut manager = SessionManager::with_clock(Box::new(clock));
    let source = TestSource::default().with(
        at(0, 0),
        vec![region(
            "spawn",
            &[
                ("heal-amount", FlagValue::Int(-2)),
                ("heal-delay", FlagValue::Int(0)),
                ("feed-amount", FlagValue::Int(-2)),
                ("feed-delay", FlagValue::Int(0)),
                ("invincible", FlagValue::State(State::Allow)),
            ],
        )],
    );
    let permissions = TestPermissions::player("Alice", 1);
    let mut player = TestPlayer::new(at(0, 0));
    manager.tick(&mut player, &source, &permissions);
    assert_eq!(player.health, 10.0);
    assert_eq!(player.food, 10);
}

#[test]
fn game_mode_changes_inside_a_region_and_restores_on_exit() {
    let clock = ManualClock::new();
    let mut manager = SessionManager::with_clock(Box::new(clock));
    let source = TestSource::default().with(
        at(1, 0),
        vec![region(
            "spawn",
            &[(
                "game-mode",
                FlagValue::Registry(String::from("minecraft:creative")),
            )],
        )],
    );
    let permissions = TestPermissions::player("Alice", 1);
    let mut player = TestPlayer::new(at(0, 0));
    manager.tick(&mut player, &source, &permissions);
    manager.test_move_to(&mut player, &source, at(1, 0), MoveType::Move, &permissions);
    assert_eq!(player.game_mode, GameMode::Creative);
    manager.test_move_to(&mut player, &source, at(2, 0), MoveType::Move, &permissions);
    assert_eq!(player.game_mode, GameMode::Survival);
}

#[test]
fn invincibility_god_mode_and_the_override_permission() {
    let clock = ManualClock::new();
    let mut manager = SessionManager::with_clock(Box::new(clock));
    let source = TestSource::default().with(
        at(0, 0),
        vec![region(
            "spawn",
            &[("invincible", FlagValue::State(State::Deny))],
        )],
    );
    let plain = TestPermissions::player("Alice", 1);
    let mut player = TestPlayer::new(at(0, 0));
    let session = manager.session(&mut player, &source, &plain);
    assert!(!session.is_invincible(&plain));

    let overriding =
        TestPermissions::player("Alice", 1).allowing("worldguard.god.override-regions");
    let mut overridden = TestPlayer::new(at(0, 0));
    manager.tick(&mut overridden, &source, &overriding);
    let session = manager.get_if_present_mut(&overridden).unwrap();
    assert!(
        !session.is_invincible(&overriding),
        "deny plus override is unset"
    );

    let god_source = TestSource::default().with(
        at(0, 0),
        vec![region(
            "spawn",
            &[("invincible", FlagValue::State(State::Allow))],
        )],
    );
    let mut god = TestPlayer::new(at(0, 0));
    manager.tick(&mut god, &god_source, &plain);
    let session = manager.get_if_present_mut(&god).unwrap();
    assert!(session.is_invincible(&plain));
    assert!(session.set_god_mode(true));
    assert!(session.god_mode());
    assert!(session.is_invincible(&plain));
    assert!(session.set_water_breathing(true));
    assert!(session.water_breathing());
}

#[test]
fn time_lock_sets_and_restores_the_players_time() {
    let clock = ManualClock::new();
    let mut manager = SessionManager::with_clock(Box::new(clock));
    let source = TestSource::default().with(
        at(1, 0),
        vec![region(
            "spawn",
            &[("time-lock", FlagValue::Text(String::from("+6000")))],
        )],
    );
    let permissions = TestPermissions::player("Alice", 1);
    let mut player = TestPlayer::new(at(0, 0));
    manager.tick(&mut player, &source, &permissions);
    assert_eq!(player.time_offset, 100);
    manager.test_move_to(&mut player, &source, at(1, 0), MoveType::Move, &permissions);
    assert_eq!(player.time_offset, 6000);
    assert!(player.time_relative);
    manager.test_move_to(&mut player, &source, at(0, 0), MoveType::Move, &permissions);
    assert_eq!(player.time_offset, 100);
    assert!(player.time_relative);
}

#[test]
fn weather_lock_sets_and_restores_the_players_weather() {
    let clock = ManualClock::new();
    let mut manager = SessionManager::with_clock(Box::new(clock));
    let source = TestSource::default().with(
        at(1, 0),
        vec![region(
            "spawn",
            &[("weather-lock", FlagValue::Registry(String::from("rain")))],
        )],
    );
    let permissions = TestPermissions::player("Alice", 1);
    let mut player = TestPlayer::new(at(0, 0));
    manager.tick(&mut player, &source, &permissions);
    manager.test_move_to(&mut player, &source, at(1, 0), MoveType::Move, &permissions);
    assert_eq!(player.weather, Some(Weather::Rain));
    manager.test_move_to(&mut player, &source, at(0, 0), MoveType::Move, &permissions);
    assert_eq!(player.weather, Some(Weather::Clear));
}

#[test]
fn notify_enter_and_leave_broadcast_the_upstream_lines() {
    let clock = ManualClock::new();
    let mut manager = SessionManager::with_clock(Box::new(clock));
    let source = TestSource::default().with(
        at(1, 0),
        vec![region(
            "spawn",
            &[
                ("notify-enter", FlagValue::Bool(true)),
                ("notify-leave", FlagValue::Bool(true)),
            ],
        )],
    );
    let permissions = TestPermissions::player("Alice", 1);
    let mut player = TestPlayer::new(at(0, 0));
    manager.tick(&mut player, &source, &permissions);
    manager.test_move_to(&mut player, &source, at(1, 0), MoveType::Move, &permissions);
    assert_eq!(
        player.notifications,
        vec!["Alice entered NOTIFY region: spawn"]
    );
    manager.test_move_to(&mut player, &source, at(0, 0), MoveType::Move, &permissions);
    assert_eq!(
        player.notifications,
        vec![
            "Alice entered NOTIFY region: spawn",
            "Alice left NOTIFY region"
        ]
    );
}

#[test]
fn bypass_is_denied_without_a_session_and_cached_for_two_seconds() {
    let clock = ManualClock::new();
    let mut manager = SessionManager::with_clock(Box::new(clock.clone()));
    let source = TestSource::default();
    let permissions = CountingPermissions::new(
        TestPermissions::player("Alice", 1).allowing(&bypass_node(&overworld())),
    );
    let mut player = TestPlayer::new(at(0, 0));

    assert!(!manager.has_bypass(&player, &overworld(), &permissions));
    assert_eq!(permissions.checks(), 0);

    manager.tick(&mut player, &source, &permissions);
    assert_eq!(permissions.checks(), 1);
    manager.tick(&mut player, &source, &permissions);
    assert_eq!(permissions.checks(), 1, "the answer is cached");

    clock.advance(Duration::from_secs(3));
    manager.tick(&mut player, &source, &permissions);
    assert_eq!(permissions.checks(), 2);

    manager.disable_permission_cache = true;
    manager.tick(&mut player, &source, &permissions);
    manager.tick(&mut player, &source, &permissions);
    assert_eq!(permissions.checks(), 4);
}

#[test]
fn disabling_bypass_sticks_and_sessions_expire() {
    let clock = ManualClock::new();
    let mut manager = SessionManager::with_clock(Box::new(clock.clone()));
    let source = TestSource::default();
    let permissions = TestPermissions::player("Alice", 1).allowing(&bypass_node(&overworld()));
    let mut player = TestPlayer::new(at(0, 0));

    let session = manager.session(&mut player, &source, &permissions);
    session.set_bypass_disabled(true);
    assert!(!manager.has_bypass(&player, &overworld(), &permissions));
    assert_eq!(manager.session_count(), 1);

    clock.advance(SESSION_LIFETIME + Duration::from_secs(1));
    assert_eq!(manager.session_count(), 0);
}

#[test]
fn remove_and_clear_drop_session_state() {
    let clock = ManualClock::new();
    let mut manager = SessionManager::with_clock(Box::new(clock));
    let source = TestSource::default();
    let permissions = TestPermissions::player("Alice", 1);
    let mut player = TestPlayer::new(at(0, 0));
    manager.tick(&mut player, &source, &permissions);
    assert_eq!(manager.session_count(), 1);
    assert!(manager.remove(&player));
    assert_eq!(manager.session_count(), 0);

    manager.tick(&mut player, &source, &permissions);
    manager.clear();
    assert_eq!(manager.session_count(), 0);
}

fn custom_factory() -> Box<dyn sunrise_worldguard::session::Handler> {
    Box::new(sunrise_worldguard::session::handler::GodMode::new())
}

#[test]
fn custom_handlers_register_after_a_known_factory_only() {
    let mut manager = SessionManager::new();
    assert!(!manager.custom_handlers_registered());
    assert!(manager.register_handler(
        sunrise_worldguard::session::handler::god_mode_factory,
        Some(sunrise_worldguard::session::handler::entry_factory)
    ));
    assert!(manager.custom_handlers_registered());
    let names = manager.handler_names();
    let entry = names.iter().position(|name| *name == "EntryFlag").unwrap();
    assert_eq!(names[entry + 1], "GodMode");
    assert!(!manager.register_handler(custom_factory, Some(custom_factory)));
    assert!(manager.unregister_handler(sunrise_worldguard::session::handler::god_mode_factory));
}

fn region_with_domains(id: &str, owner: &str, member: &str) -> Region {
    let mut region = Region::new(
        RegionId::new(id).unwrap(),
        Shape::cuboid(pos(0, 0, 0), pos(1, 1, 1)),
    );
    region.owners.players.insert(owner.to_ascii_lowercase());
    region.members.players.insert(member.to_ascii_lowercase());
    region
}

#[test]
fn the_permission_pattern_matches_owner_member_and_non_member() {
    let region = region_with_domains("spawn", "owner", "member");
    assert_eq!(
        pattern_nodes("redefine", &region.id),
        vec![
            "worldguard.region.redefine.own.spawn",
            "worldguard.region.redefine.member.spawn",
            "worldguard.region.redefine.spawn",
        ]
    );

    let owner =
        TestPermissions::player("Owner", 1).allowing("worldguard.region.redefine.own.spawn");
    assert!(RegionPermissionModel::new(&owner).may_redefine(&region));

    let owner_via_member =
        TestPermissions::player("Owner", 1).allowing("worldguard.region.redefine.member.spawn");
    assert!(RegionPermissionModel::new(&owner_via_member).may_redefine(&region));

    let member =
        TestPermissions::player("Member", 2).allowing("worldguard.region.redefine.member.spawn");
    assert!(RegionPermissionModel::new(&member).may_redefine(&region));
    let member_with_bare =
        TestPermissions::player("Member", 2).allowing("worldguard.region.redefine.spawn");
    assert!(!RegionPermissionModel::new(&member_with_bare).may_redefine(&region));

    let stranger =
        TestPermissions::player("Stranger", 3).allowing("worldguard.region.redefine.spawn");
    assert!(RegionPermissionModel::new(&stranger).may_redefine(&region));
    let stranger_with_own =
        TestPermissions::player("Stranger", 3).allowing("worldguard.region.redefine.own.spawn");
    assert!(!RegionPermissionModel::new(&stranger_with_own).may_redefine(&region));

    let console = TestPermissions::console();
    assert!(RegionPermissionModel::new(&console).may_redefine(&region));
}

#[test]
fn plugin_nodes_and_flag_value_nodes_are_exact() {
    let region = region_with_domains("spawn", "owner", "member");
    let permissions = TestPermissions::player("Owner", 1)
        .allowing("worldguard.region.define")
        .allowing("worldguard.region.claim")
        .allowing("worldguard.region.unlimited")
        .allowing("worldguard.region.load")
        .allowing("worldguard.region.save")
        .allowing("worldguard.region.list")
        .allowing("worldguard.region.list.own")
        .allowing("worldguard.region.flag.regions.own.spawn")
        .allowing("worldguard.region.addowner.own.spawn");
    let model = RegionPermissionModel::new(&permissions);
    assert!(model.may_define());
    assert!(model.may_claim());
    assert!(model.may_claim_regions_unbounded());
    assert!(model.may_force_load_regions());
    assert!(model.may_force_save_regions());
    assert!(model.may_list());
    assert!(model.may_list_target(Some("owner")));
    assert!(
        model.may_list_target(Some("someone-else")),
        "others fall back to list"
    );
    assert!(model.may_set_flag(&region));
    assert!(model.may_add_owners(&region));

    let own_only = TestPermissions::player("Owner", 1).allowing("worldguard.region.list.own");
    let model = RegionPermissionModel::new(&own_only);
    assert!(model.may_list_target(Some("owner")));
    assert!(!model.may_list_target(Some("someone-else")));
    assert!(!model.may_list());

    let flag_permissions = TestPermissions::player("Owner", 1)
        .allowing("worldguard.region.flag.flags.build.own.spawn")
        .allowing("worldguard.region.flag.flags.build.allow.own.spawn");
    let model = RegionPermissionModel::new(&flag_permissions);
    assert!(model.may_set_named_flag(&region, "build"));
    assert!(model.may_set_flag_value(&region, "build", Some("ALLOW")));
    assert!(!model.may_set_flag_value(&region, "build", Some("deny")));
}

#[test]
fn flag_values_are_sanitised_like_upstream() {
    assert_eq!(sanitise_flag_value(None), "unset");
    assert_eq!(sanitise_flag_value(Some(" ALLOW! ")), "allow");
    assert_eq!(sanitise_flag_value(Some("a-b_c.d")), "abcd");
    let long = "A".repeat(30);
    assert_eq!(sanitise_flag_value(Some(&long)).len(), 20);
}

#[test]
fn bypass_and_region_contexts_are_shared_with_the_permission_lens() {
    let world = overworld();
    let permissions = TestPermissions::player("Owner", 1).allowing(&bypass_node(&world));
    assert!(may_bypass(&permissions, &world));
    assert!(!may_bypass(&TestPermissions::console(), &world));
    assert_eq!(
        bypass_node(&world),
        "worldguard.region.bypass.minecraft:overworld"
    );

    let owned = region_with_domains("spawn", "owner", "member");
    let mut foreign = Region::new(
        RegionId::new("market").unwrap(),
        Shape::cuboid(pos(0, 0, 0), pos(1, 1, 1)),
    );
    foreign.members.players.insert(String::from("owner"));

    let contexts = region_contexts(&[owned.clone(), foreign.clone()], &permissions);
    assert_eq!(
        contexts.get("region").unwrap(),
        &BTreeSet::from([String::from("market"), String::from("spawn")])
    );
    assert_eq!(
        contexts.get("region-owner").unwrap(),
        &BTreeSet::from([String::from("spawn")])
    );

    let stranger = TestPermissions::player("Stranger", 9);
    let contexts = region_contexts(&[owned, foreign], &stranger);
    assert_eq!(contexts.get("region").unwrap().len(), 2);
    assert!(!contexts.contains_key("region-owner"));
}

#[test]
fn region_builds_members_from_uuids_and_groups() {
    let mut by_uuid = Region::new(
        RegionId::new("uuid-owned").unwrap(),
        Shape::cuboid(pos(0, 0, 0), pos(1, 1, 1)),
    );
    by_uuid.owners.unique_ids.insert(42);
    let via_uuid = TestPermissions::player("NotTheName", 42)
        .allowing("worldguard.region.flag.regions.own.uuid-owned");
    assert!(RegionPermissionModel::new(&via_uuid).may_set_flag(&by_uuid));

    let mut by_group = Region::new(
        RegionId::new("group-owned").unwrap(),
        Shape::cuboid(pos(0, 0, 0), pos(1, 1, 1)),
    );
    by_group.owners.groups.insert(String::from("admin"));
    let mut group_permissions = TestPermissions::player("Alice", 7)
        .allowing("worldguard.region.flag.regions.own.group-owned");
    group_permissions.groups = vec![String::from("admin")];
    assert!(RegionPermissionModel::new(&group_permissions).may_set_flag(&by_group));
}
