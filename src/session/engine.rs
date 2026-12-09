//! The session engine.
//!
//! A session is the per-player state the flag handlers keep between ticks:
//! where the player last stood, which regions they were in, and the values the
//! handlers have already reacted to. It deliberately holds no game types: the
//! adapter implements [`Player`] and [`RegionSource`], and all queries go
//! through the frozen [`ApplicableRegionSet`] surface.
//!
//! The manager here mirrors upstream `AbstractSessionManager`: sessions are
//! cached per player, the bypass decision is cached per `(world, player)` for
//! two seconds, and the decision is never made unless a session exists and the
//! player has not disabled bypass with `/rg bypass`.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::domain::Member;
use crate::flag::state::State;
use crate::geom::BlockPos;
use crate::ids::{RegionId, WorldId};
use crate::permission::{self, PermissionLens};
use crate::query::ApplicableRegionSet;
use crate::session::MoveType;
use crate::session::handler::{self, CrossContext, Handler, InitContext, TickContext};

/// How often the server calls [`SessionManager::tick`], in ticks.
pub const RUN_DELAY: u32 = 20;
/// How long an untouched session stays cached, upstream's ten minutes.
pub const SESSION_LIFETIME: Duration = Duration::from_secs(10 * 60);
/// How long a bypass permission answer stays cached, upstream's two seconds.
pub const BYPASS_CACHE_LIFETIME: Duration = Duration::from_secs(2);

/// Where a player stands: a world and an exact block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    /// The dimension.
    pub world: WorldId,
    /// The block position.
    pub pos: BlockPos,
}

impl Position {
    /// A position in a world.
    pub fn new(world: WorldId, pos: BlockPos) -> Self {
        Self { world, pos }
    }
}

/// The game mode a `game-mode` flag or a handler can switch to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameMode {
    /// Survival.
    Survival,
    /// Creative.
    Creative,
    /// Adventure.
    Adventure,
    /// Spectator.
    Spectator,
}

impl GameMode {
    /// Parse a registry id, accepting both `creative` and `minecraft:creative`.
    pub fn parse(input: &str) -> Option<Self> {
        let name = input
            .trim()
            .rsplit(':')
            .next()
            .unwrap_or(input)
            .to_ascii_lowercase();
        Some(match name.as_str() {
            "survival" => GameMode::Survival,
            "creative" => GameMode::Creative,
            "adventure" => GameMode::Adventure,
            "spectator" => GameMode::Spectator,
            _ => return None,
        })
    }

    /// Whether the mode is survival or adventure, the modes healing and
    /// feeding treat as "alive".
    pub fn is_survival_like(self) -> bool {
        matches!(self, GameMode::Survival | GameMode::Adventure)
    }
}

/// The weather a `weather-lock` flag can pin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weather {
    /// Clear skies.
    Clear,
    /// Rain or snow.
    Rain,
    /// A thunderstorm.
    Thunder,
}

impl Weather {
    /// Parse a registry id, accepting both `rain` and `minecraft:rain`.
    pub fn parse(input: &str) -> Option<Self> {
        let name = input
            .trim()
            .rsplit(':')
            .next()
            .unwrap_or(input)
            .to_ascii_lowercase();
        Some(match name.as_str() {
            "clear" => Weather::Clear,
            "rain" | "raining" => Weather::Rain,
            "thunder" | "thundering" => Weather::Thunder,
            _ => return None,
        })
    }
}

/// What a handler needs from a player. The adapter implements this over the
/// live player; tests implement it over plain state.
pub trait Player {
    /// The player's stable identity, used to key sessions and bypass caches.
    fn id(&self) -> u128;
    /// The display name.
    fn name(&self) -> &str;
    /// The current position.
    fn position(&self) -> Position;
    /// The membership identity used for flag resolution.
    fn member(&self) -> Member;

    /// Current health.
    fn health(&self) -> f64;
    /// Maximum health.
    fn max_health(&self) -> f64;
    /// Set health, clamped by the implementation.
    fn set_health(&mut self, health: f64);

    /// Current food level.
    fn food_level(&self) -> i32;
    /// Set the food level.
    fn set_food_level(&mut self, food: i32);
    /// Current saturation.
    fn saturation(&self) -> f32;
    /// Set saturation.
    fn set_saturation(&mut self, saturation: f32);

    /// Current game mode.
    fn game_mode(&self) -> GameMode;
    /// Switch game mode.
    fn set_game_mode(&mut self, mode: GameMode);
    /// The platform's default game mode.
    fn default_game_mode(&self) -> GameMode {
        GameMode::Survival
    }

    /// Whether the player's client time is relative to the world time.
    fn is_player_time_relative(&self) -> bool;
    /// The player's current time offset.
    fn player_time_offset(&self) -> i64;
    /// Pin the player's time.
    fn set_player_time(&mut self, time: i64, relative: bool);

    /// The player's pinned weather, if any.
    fn player_weather(&self) -> Option<Weather>;
    /// Pin the player's weather.
    fn set_player_weather(&mut self, weather: Weather);
    /// Drop the weather pin.
    fn reset_player_weather(&mut self);

    /// Send a chat message to the player.
    fn send_chat(&mut self, message: &str);
    /// Send a title to the player.
    fn send_title(&mut self, message: &str);
    /// Broadcast a notify-enter / notify-leave line.
    fn notify(&mut self, message: &str);
}

/// Where a session asks for the regions at a position.
pub trait RegionSource {
    /// The applicable set at a position, always defined.
    fn applicable(&self, world: &WorldId, pos: BlockPos) -> Box<dyn ApplicableRegionSet>;
}

/// A monotonic clock, injected so session and bypass lifetimes are testable
/// without sleeping.
pub trait Clock: Send + Sync {
    /// The current instant.
    fn now(&self) -> Instant;
}

/// The wall clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// A factory for a default or custom handler.
pub type HandlerFactory = fn() -> Box<dyn Handler>;

/// The fourteen default handlers in upstream registration order.
pub fn default_handlers() -> Vec<Box<dyn Handler>> {
    vec![
        Box::new(handler::HealFlag::new()),
        Box::new(handler::FeedFlag::new()),
        Box::new(handler::NotifyEntryFlag::new()),
        Box::new(handler::NotifyExitFlag::new()),
        Box::new(handler::EntryFlag::new()),
        Box::new(handler::ExitFlag::new()),
        Box::new(handler::FarewellFlag::new()),
        Box::new(handler::GreetingFlag::new()),
        Box::new(handler::GameModeFlag::new()),
        Box::new(handler::InvincibilityFlag::new()),
        Box::new(handler::TimeLockFlag::new()),
        Box::new(handler::WeatherLockFlag::new()),
        Box::new(handler::GodMode::new()),
        Box::new(handler::WaterBreathing::new()),
    ]
}

/// One player's cached session.
pub struct Session {
    handlers: Vec<Box<dyn Handler>>,
    last_valid: Option<Position>,
    last_regions: Vec<RegionId>,
    need_refresh: bool,
    initialized: bool,
    bypass_disabled: bool,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    /// A session with the default handlers, not yet initialized.
    pub fn new() -> Self {
        Self {
            handlers: default_handlers(),
            last_valid: None,
            last_regions: Vec::new(),
            need_refresh: false,
            initialized: false,
            bypass_disabled: false,
        }
    }

    /// A session with an explicit handler list, for tests and custom servers.
    pub fn with_handlers(handlers: Vec<Box<dyn Handler>>) -> Self {
        Self {
            handlers,
            ..Self::default()
        }
    }

    /// The handler names, in registration order.
    pub fn handler_names(&self) -> Vec<&'static str> {
        self.handlers.iter().map(|handler| handler.name()).collect()
    }

    /// Whether the session has been initialized.
    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    /// The last position a movement was accepted at.
    pub fn last_valid(&self) -> Option<&Position> {
        self.last_valid.as_ref()
    }

    /// Whether the player disabled bypass for this session.
    pub fn has_bypass_disabled(&self) -> bool {
        self.bypass_disabled
    }

    /// Toggle bypass for this session, as `/rg bypass` does.
    pub fn set_bypass_disabled(&mut self, disabled: bool) {
        self.bypass_disabled = disabled;
    }

    /// Whether any handler currently grants invincibility.
    pub fn is_invincible(&self, permissions: &dyn PermissionLens) -> bool {
        let mut invincible = false;
        for handler in &self.handlers {
            match handler.invincibility(permissions) {
                Some(State::Deny) => return false,
                Some(State::Allow) => invincible = true,
                None => {}
            }
        }
        invincible
    }

    /// The session's god mode, if a GodMode handler is registered.
    pub fn god_mode(&self) -> bool {
        self.handlers.iter().any(|handler| handler.god_mode())
    }

    /// Set god mode on the registered handler.
    pub fn set_god_mode(&mut self, value: bool) -> bool {
        let mut found = false;
        for handler in &mut self.handlers {
            if handler.is_god_mode_handler() {
                handler.set_god_mode(value);
                found = true;
            }
        }
        found
    }

    /// The session's water-breathing state.
    pub fn water_breathing(&self) -> bool {
        self.handlers
            .iter()
            .any(|handler| handler.water_breathing())
    }

    /// Set water breathing on the registered handler.
    pub fn set_water_breathing(&mut self, value: bool) -> bool {
        let mut found = false;
        for handler in &mut self.handlers {
            if handler.is_water_breathing_handler() {
                handler.set_water_breathing(value);
                found = true;
            }
        }
        found
    }

    fn init_context<'a>(
        player: &'a mut dyn Player,
        position: Position,
        set: &'a dyn ApplicableRegionSet,
        bypass: bool,
    ) -> InitContext<'a> {
        InitContext {
            player,
            position,
            set,
            bypass,
        }
    }

    /// Initialize the session at the player's current position.
    pub fn initialize(
        &mut self,
        player: &mut dyn Player,
        source: &dyn RegionSource,
        bypass: bool,
        announce_bypass: bool,
        permissions: &dyn PermissionLens,
    ) {
        let position = player.position();
        let set = source.applicable(&position.world, position.pos);
        self.last_valid = Some(position.clone());
        self.last_regions = region_ids(set.regions());
        if announce_bypass && permissions.has_permission("worldguard.region.toggle-bypass") {
            let status = if self.bypass_disabled { "not " } else { "" };
            let message = format!(
                "You are {status}bypassing region protection. You can toggle this with /rg bypass"
            );
            player.send_chat(&message);
        }
        for handler in &mut self.handlers {
            let mut context = Self::init_context(player, position.clone(), set.as_ref(), bypass);
            handler.initialize(&mut context);
        }
        self.initialized = true;
    }

    /// Uninitialize the session, letting handlers restore their state.
    pub fn uninitialize(
        &mut self,
        player: &mut dyn Player,
        source: &dyn RegionSource,
        bypass: bool,
    ) {
        let position = player.position();
        let set = source.applicable(&position.world, position.pos);
        for handler in &mut self.handlers {
            let mut context = Self::init_context(player, position.clone(), set.as_ref(), bypass);
            handler.uninitialize(&mut context);
        }
        self.last_valid = None;
        self.last_regions.clear();
        self.initialized = false;
    }

    /// Reset and re-initialize, as `/wg flushstates` does.
    pub fn reset_state(
        &mut self,
        player: &mut dyn Player,
        source: &dyn RegionSource,
        bypass: bool,
        permissions: &dyn PermissionLens,
    ) {
        self.uninitialize(player, source, bypass);
        self.initialize(player, source, bypass, false, permissions);
        self.need_refresh = true;
    }

    /// Run every handler's per-tick work.
    pub fn tick(
        &mut self,
        player: &mut dyn Player,
        source: &dyn RegionSource,
        now: Instant,
        permissions: &dyn PermissionLens,
    ) {
        let position = player.position();
        let set = source.applicable(&position.world, position.pos);
        let invincible = self.is_invincible(permissions);
        for handler in &mut self.handlers {
            let mut context = TickContext {
                player,
                set: set.as_ref(),
                now,
                invincible,
            };
            handler.tick(&mut context);
        }
    }

    /// Test moving to `to`.
    ///
    /// Returns `Some(last_valid)` when a handler refuses the movement; the
    /// caller must put the player back there. A refused movement never updates
    /// the last position, exactly as upstream's `Session#testMoveTo`.
    pub fn test_move_to(
        &mut self,
        player: &mut dyn Player,
        source: &dyn RegionSource,
        to: Position,
        move_type: MoveType,
        bypass: bool,
        now: Instant,
    ) -> Option<Position> {
        let from = self.last_valid.clone()?;

        let forced = std::mem::replace(&mut self.need_refresh, false);
        if !forced && from == to {
            return None;
        }

        let to_set = source.applicable(&to.world, to.pos);
        let entered = difference(to_set.as_ref(), &self.last_regions);
        let exited = difference_ids(&self.last_regions, to_set.regions());

        for handler in &mut self.handlers {
            let mut context = CrossContext {
                player,
                from: from.clone(),
                to: to.clone(),
                to_set: to_set.as_ref(),
                entered: &entered,
                exited: &exited,
                move_type,
                bypass,
                now,
            };
            if !handler.test_move_to(&mut context) && move_type.is_cancellable() {
                return Some(from);
            }
        }

        for handler in &mut self.handlers {
            let mut context = CrossContext {
                player,
                from: from.clone(),
                to: to.clone(),
                to_set: to_set.as_ref(),
                entered: &entered,
                exited: &exited,
                move_type,
                bypass,
                now,
            };
            if !handler.on_cross_boundary(&mut context) && move_type.is_cancellable() {
                return Some(from);
            }
        }

        self.last_valid = Some(to);
        self.last_regions = region_ids(to_set.regions());
        None
    }
}

fn region_ids(regions: &[crate::region::Region]) -> Vec<RegionId> {
    regions.iter().map(|region| region.id.clone()).collect()
}

fn difference(set: &dyn ApplicableRegionSet, before: &[RegionId]) -> Vec<RegionId> {
    set.regions()
        .iter()
        .filter(|region| !before.contains(&region.id))
        .map(|region| region.id.clone())
        .collect()
}

fn difference_ids(before: &[RegionId], after: &[crate::region::Region]) -> Vec<RegionId> {
    before
        .iter()
        .filter(|id| !after.iter().any(|region| &region.id == *id))
        .cloned()
        .collect()
}

struct SessionEntry {
    session: Session,
    last_access: Instant,
}

/// The per-server session cache and the bypass decision cache.
pub struct SessionManager {
    sessions: HashMap<u128, SessionEntry>,
    bypass: HashMap<(String, u128), (bool, Instant)>,
    clock: Box<dyn Clock>,
    factories: Vec<HandlerFactory>,
    custom: bool,
    pub disable_default_bypass: bool,
    pub announce_bypass_status: bool,
    pub disable_permission_cache: bool,
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionManager {
    /// A manager with the default handlers and the wall clock.
    pub fn new() -> Self {
        Self::with_clock(Box::new(SystemClock))
    }

    /// A manager with an injected clock.
    pub fn with_clock(clock: Box<dyn Clock>) -> Self {
        Self {
            sessions: HashMap::new(),
            bypass: HashMap::new(),
            clock,
            factories: default_factories(),
            custom: false,
            disable_default_bypass: false,
            announce_bypass_status: false,
            disable_permission_cache: false,
        }
    }

    /// The handler factory names currently registered, in order.
    pub fn handler_names(&self) -> Vec<&'static str> {
        self.factories
            .iter()
            .map(|factory| factory().name())
            .collect()
    }

    /// Whether a non-default handler was ever registered.
    pub fn custom_handlers_registered(&self) -> bool {
        self.custom
    }

    /// Register a custom handler factory, optionally after an existing one.
    ///
    /// Returns `false` when `after` names a factory that is not registered.
    pub fn register_handler(
        &mut self,
        factory: HandlerFactory,
        after: Option<HandlerFactory>,
    ) -> bool {
        self.custom = true;
        let index = match after {
            None => {
                self.factories.push(factory);
                return true;
            }
            Some(after) => match self
                .factories
                .iter()
                .position(|candidate| std::ptr::fn_addr_eq(*candidate, after))
            {
                Some(index) => index,
                None => return false,
            },
        };
        self.factories.insert(index + 1, factory);
        true
    }

    /// Remove a handler factory. Existing sessions keep their handlers.
    pub fn unregister_handler(&mut self, factory: HandlerFactory) -> bool {
        match self
            .factories
            .iter()
            .position(|candidate| std::ptr::fn_addr_eq(*candidate, factory))
        {
            Some(index) => {
                self.factories.remove(index);
                true
            }
            None => false,
        }
    }

    /// The cached session, if one exists and has not expired.
    pub fn get_if_present(&mut self, player: &dyn Player) -> Option<&Session> {
        let now = self.clock.now();
        self.expire(now);
        self.sessions.get(&player.id()).map(|entry| &entry.session)
    }

    /// The cached session, if one exists, updating its access time.
    pub fn get_if_present_mut(&mut self, player: &dyn Player) -> Option<&mut Session> {
        let now = self.clock.now();
        self.expire(now);
        self.sessions.get_mut(&player.id()).map(|entry| {
            entry.last_access = now;
            &mut entry.session
        })
    }

    /// The player's session, created and initialized when absent.
    pub fn session<'a>(
        &'a mut self,
        player: &mut dyn Player,
        source: &dyn RegionSource,
        permissions: &dyn PermissionLens,
    ) -> &'a mut Session {
        let now = self.clock.now();
        self.expire(now);
        let id = player.id();
        if !self.sessions.contains_key(&id) {
            let mut session = Session::with_handlers(new_handlers(&self.factories));
            session.set_bypass_disabled(self.disable_default_bypass);
            self.sessions.insert(
                id,
                SessionEntry {
                    session,
                    last_access: now,
                },
            );
        }
        if let Some(entry) = self.sessions.get_mut(&id) {
            entry.last_access = now;
        }

        let bypass = self.has_bypass(player, &player.position().world, permissions);
        let announce = self.announce_bypass_status;
        let entry = match self.sessions.get_mut(&id) {
            Some(entry) => entry,
            None => {
                unreachable!("the session was just inserted")
            }
        };
        if !entry.session.is_initialized() {
            entry
                .session
                .initialize(player, source, bypass, announce, permissions);
        }
        &mut entry.session
    }

    /// Whether the player may bypass region protection in a world.
    ///
    /// Mirrors upstream: no session means no bypass, a session with bypass
    /// disabled means no bypass, and the permission answer is cached for two
    /// seconds unless caching is disabled.
    pub fn has_bypass(
        &mut self,
        player: &dyn Player,
        world: &WorldId,
        permissions: &dyn PermissionLens,
    ) -> bool {
        let now = self.clock.now();
        self.expire(now);
        let id = player.id();
        let disabled = match self.sessions.get_mut(&id) {
            Some(entry) => {
                entry.last_access = now;
                entry.session.has_bypass_disabled()
            }
            None => return false,
        };
        if disabled {
            return false;
        }

        if self.disable_permission_cache {
            return permissions.has_permission(&permission::bypass_node(world));
        }

        let key = (world.as_str().to_owned(), id);
        if let Some((allowed, checked)) = self.bypass.get(&key)
            && now.saturating_duration_since(*checked) < BYPASS_CACHE_LIFETIME
        {
            return *allowed;
        }

        let allowed = permissions.has_permission(&permission::bypass_node(world));
        self.bypass.insert(key, (allowed, now));
        allowed
    }

    /// Tick the player's session, creating it when absent.
    pub fn tick(
        &mut self,
        player: &mut dyn Player,
        source: &dyn RegionSource,
        permissions: &dyn PermissionLens,
    ) {
        let now = self.clock.now();
        let session = self.session(player, source, permissions);
        session.tick(player, source, now, permissions);
    }

    /// Test a movement, creating the session when absent.
    ///
    /// Returns the position the player must be moved back to when a handler
    /// refuses the movement.
    pub fn test_move_to(
        &mut self,
        player: &mut dyn Player,
        source: &dyn RegionSource,
        to: Position,
        move_type: MoveType,
        permissions: &dyn PermissionLens,
    ) -> Option<Position> {
        let now = self.clock.now();
        let world = to.world.clone();
        let bypass = self.has_bypass(player, &world, permissions);
        let session = self.session(player, source, permissions);
        session.test_move_to(player, source, to, move_type, bypass, now)
    }

    /// Reset one player's session, as `/wg flushstates <player>` does.
    pub fn reset_state(
        &mut self,
        player: &mut dyn Player,
        source: &dyn RegionSource,
        permissions: &dyn PermissionLens,
    ) {
        let world = player.position().world;
        let bypass = self.has_bypass(player, &world, permissions);
        if let Some(session) = self.get_if_present_mut(player) {
            session.reset_state(player, source, bypass, permissions);
        }
    }

    /// Drop a player's session, as disconnect does.
    pub fn remove(&mut self, player: &dyn Player) -> bool {
        self.sessions.remove(&player.id()).is_some()
    }

    /// Drop every session and every cached bypass answer.
    pub fn clear(&mut self) {
        self.sessions.clear();
        self.bypass.clear();
    }

    /// The number of live sessions.
    pub fn session_count(&mut self) -> usize {
        let now = self.clock.now();
        self.expire(now);
        self.sessions.len()
    }

    fn expire(&mut self, now: Instant) {
        self.sessions
            .retain(|_, entry| now.saturating_duration_since(entry.last_access) < SESSION_LIFETIME);
        self.bypass.retain(|_, (_, checked)| {
            now.saturating_duration_since(*checked) < BYPASS_CACHE_LIFETIME
        });
    }
}

fn new_handlers(factories: &[HandlerFactory]) -> Vec<Box<dyn Handler>> {
    factories.iter().map(|factory| factory()).collect()
}

fn default_factories() -> Vec<HandlerFactory> {
    vec![
        handler::heal_factory,
        handler::feed_factory,
        handler::notify_entry_factory,
        handler::notify_exit_factory,
        handler::entry_factory,
        handler::exit_factory,
        handler::farewell_factory,
        handler::greeting_factory,
        handler::game_mode_factory,
        handler::invincibility_factory,
        handler::time_lock_factory,
        handler::weather_lock_factory,
        handler::god_mode_factory,
        handler::water_breathing_factory,
    ]
}
