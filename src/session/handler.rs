//! The fourteen default handlers, in upstream registration order:
//! heal, feed, notify-enter, notify-exit, entry, exit, farewell, greeting,
//! game-mode, invincibility, time-lock, weather-lock, god, water-breathing.
//!
//! Each handler is a small state machine over the frozen
//! [`ApplicableRegionSet`] surface. The only game access is through
//! [`Player`], so the same handlers run in tests and on the live server.

use std::time::Instant;

use crate::domain::Member;
use crate::flag::state::{FlagValue, State};
use crate::ids::RegionId;
use crate::permission::PermissionLens;
use crate::query::ApplicableRegionSet;
use crate::resolve::PlayerSubject;
use crate::session::MoveType;
use crate::session::engine::{GameMode, Player, Position, Weather};

use super::engine::HandlerFactory;

/// The two-second throttle both deny-message handlers use.
const MESSAGE_THRESHOLD: f64 = 2.0;
/// The permission that lets invincibility be overridden by god mode rules.
const GOD_OVERRIDE: &str = "worldguard.god.override-regions";

/// The context for handler initialization.
pub struct InitContext<'a> {
    /// The player being initialized.
    pub player: &'a mut dyn Player,
    /// The current position.
    pub position: Position,
    /// The regions at the current position.
    pub set: &'a dyn ApplicableRegionSet,
    /// Whether the player may bypass protection.
    pub bypass: bool,
}

/// The context for a per-tick handler call.
pub struct TickContext<'a> {
    /// The player being ticked.
    pub player: &'a mut dyn Player,
    /// The regions at the current position.
    pub set: &'a dyn ApplicableRegionSet,
    /// The current instant.
    pub now: Instant,
    /// Whether the session currently grants invincibility.
    pub invincible: bool,
}

/// The context for a movement test or boundary crossing.
pub struct CrossContext<'a> {
    /// The player moving.
    pub player: &'a mut dyn Player,
    /// The last accepted position.
    pub from: Position,
    /// The position being tested.
    pub to: Position,
    /// The regions at the destination.
    pub to_set: &'a dyn ApplicableRegionSet,
    /// Regions entered by this movement.
    pub entered: &'a [RegionId],
    /// Regions left by this movement.
    pub exited: &'a [RegionId],
    /// How the player moved.
    pub move_type: MoveType,
    /// Whether the player may bypass protection.
    pub bypass: bool,
    /// The current instant.
    pub now: Instant,
}

/// One session handler.
pub trait Handler: Send {
    /// The handler's upstream class name, for ordering checks.
    fn name(&self) -> &'static str;

    /// Initialize the handler at the player's current position.
    fn initialize(&mut self, _context: &mut InitContext<'_>) {}

    /// Restore whatever the handler changed.
    fn uninitialize(&mut self, _context: &mut InitContext<'_>) {}

    /// Test whether the movement may proceed.
    fn test_move_to(&mut self, _context: &mut CrossContext<'_>) -> bool {
        true
    }

    /// React to a successful movement.
    fn on_cross_boundary(&mut self, _context: &mut CrossContext<'_>) -> bool {
        true
    }

    /// Run one tick of the handler.
    fn tick(&mut self, _context: &mut TickContext<'_>) {}

    /// The handler's contribution to invincibility.
    fn invincibility(&self, _permissions: &dyn PermissionLens) -> Option<State> {
        None
    }

    /// Whether this is the god-mode handler.
    fn is_god_mode_handler(&self) -> bool {
        false
    }

    /// The handler's god-mode state.
    fn god_mode(&self) -> bool {
        false
    }

    /// Set god mode.
    fn set_god_mode(&mut self, _value: bool) {}

    /// Whether this is the water-breathing handler.
    fn is_water_breathing_handler(&self) -> bool {
        false
    }

    /// The handler's water-breathing state.
    fn water_breathing(&self) -> bool {
        false
    }

    /// Set water breathing.
    fn set_water_breathing(&mut self, _value: bool) {}
}

fn subject_player(player: &dyn Player) -> Member {
    player.member()
}

fn query_state(set: &dyn ApplicableRegionSet, player: &dyn Player, flag: &str) -> Option<State> {
    let member = subject_player(player);
    set.query_state(Some(&PlayerSubject(&member)), flag)
}

fn query_bool(set: &dyn ApplicableRegionSet, player: &dyn Player, flag: &str) -> Option<bool> {
    let member = subject_player(player);
    match set.query_value(Some(&PlayerSubject(&member)), flag) {
        Some(FlagValue::Bool(value)) => Some(value),
        _ => None,
    }
}

fn query_int(set: &dyn ApplicableRegionSet, player: &dyn Player, flag: &str) -> Option<i64> {
    let member = subject_player(player);
    match set.query_value(Some(&PlayerSubject(&member)), flag) {
        Some(FlagValue::Int(value)) => Some(value),
        _ => None,
    }
}

fn query_float(set: &dyn ApplicableRegionSet, player: &dyn Player, flag: &str) -> Option<f64> {
    let member = subject_player(player);
    match set.query_value(Some(&PlayerSubject(&member)), flag) {
        Some(FlagValue::Float(value)) => Some(value.0),
        _ => None,
    }
}

fn query_text(set: &dyn ApplicableRegionSet, player: &dyn Player, flag: &str) -> Option<String> {
    let member = subject_player(player);
    match set.query_value(Some(&PlayerSubject(&member)), flag) {
        Some(FlagValue::Text(value)) => Some(value),
        _ => None,
    }
}

fn query_registry(
    set: &dyn ApplicableRegionSet,
    player: &dyn Player,
    flag: &str,
) -> Option<String> {
    let member = subject_player(player);
    match set.query_value(Some(&PlayerSubject(&member)), flag) {
        Some(FlagValue::Registry(value)) => Some(value),
        _ => None,
    }
}

fn text_values(set: &dyn ApplicableRegionSet, player: &dyn Player, flag: &str) -> Vec<String> {
    let member = subject_player(player);
    set.query_all_values(Some(&PlayerSubject(&member)), flag)
        .into_iter()
        .filter_map(|value| match value {
            FlagValue::Text(text) => Some(text),
            _ => None,
        })
        .collect()
}

/// The full farewell/greeting stack: resolved values plus every raw region
/// value, because lower-priority regions are not part of the winning answer.
fn message_stack(set: &dyn ApplicableRegionSet, player: &dyn Player, flag: &str) -> Vec<String> {
    let mut messages: Vec<String> = Vec::new();
    for message in text_values(set, player, flag) {
        push_unique(&mut messages, message);
    }
    for region in set.regions() {
        if let Some(FlagValue::Text(message)) = region.flag(flag) {
            push_unique(&mut messages, message.clone());
        }
    }
    messages
}

fn push_unique(values: &mut Vec<String>, value: String) {
    if !values.contains(&value) {
        values.push(value);
    }
}

fn is_same_block(
    from: &Position,
    to: &Position,
    entered: &[RegionId],
    exited: &[RegionId],
) -> bool {
    from == to && entered.is_empty() && exited.is_empty()
}

fn message_due(last: Option<Instant>, now: Instant) -> bool {
    match last {
        None => true,
        Some(last) => now.saturating_duration_since(last).as_secs_f64() > MESSAGE_THRESHOLD,
    }
}

fn seconds_due(last: Option<Instant>, now: Instant, seconds: i64) -> bool {
    match last {
        None => true,
        Some(last) => now.saturating_duration_since(last).as_secs_f64() > seconds as f64,
    }
}

fn send_deny_message(
    player: &mut dyn Player,
    message: Option<String>,
    last_message: &mut Option<Instant>,
    now: Instant,
) {
    if !message_due(*last_message, now) {
        return;
    }
    if let Some(message) = message
        && !message.is_empty()
    {
        player.send_chat(&message);
        *last_message = Some(now);
    }
}

/// The heal handler: `heal-amount`, `heal-delay`, `heal-min-health` and
/// `heal-max-health`.
pub struct HealFlag {
    last_heal: Option<Instant>,
}

impl HealFlag {
    /// A handler with no previous heal.
    pub fn new() -> Self {
        Self { last_heal: None }
    }
}

impl Default for HealFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl Handler for HealFlag {
    fn name(&self) -> &'static str {
        "HealFlag"
    }

    fn tick(&mut self, context: &mut TickContext<'_>) {
        let player = &mut *context.player;
        if player.health() <= 0.0 {
            return;
        }
        let amount = match query_int(context.set, player, "heal-amount") {
            Some(amount) => amount,
            None => return,
        };
        let delay = match query_int(context.set, player, "heal-delay") {
            Some(delay) if delay >= 0 => delay,
            _ => return,
        };
        if amount == 0 {
            return;
        }
        if amount < 0 && (context.invincible || !player.game_mode().is_survival_like()) {
            return;
        }

        let max_health = player.max_health();
        let min = query_float(context.set, player, "heal-min-health")
            .unwrap_or(0.0)
            .min(max_health);
        let max = query_float(context.set, player, "heal-max-health")
            .unwrap_or(max_health)
            .min(max_health);

        if player.health() >= max && amount > 0 {
            return;
        }

        if delay <= 0 {
            player.set_health(if amount > 0 { max } else { min });
            self.last_heal = Some(context.now);
        } else if seconds_due(self.last_heal, context.now, delay) {
            let health = (player.health() + amount as f64).clamp(min, max);
            player.set_health(health);
            self.last_heal = Some(context.now);
        }
    }
}

/// The feed handler: `feed-amount`, `feed-delay`, `feed-min-hunger` and
/// `feed-max-hunger`.
pub struct FeedFlag {
    last_feed: Option<Instant>,
}

impl FeedFlag {
    /// A handler with no previous feed.
    pub fn new() -> Self {
        Self { last_feed: None }
    }
}

impl Default for FeedFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl Handler for FeedFlag {
    fn name(&self) -> &'static str {
        "FeedFlag"
    }

    fn tick(&mut self, context: &mut TickContext<'_>) {
        let player = &mut *context.player;
        let amount = match query_int(context.set, player, "feed-amount") {
            Some(amount) => amount,
            None => return,
        };
        let delay = match query_int(context.set, player, "feed-delay") {
            Some(delay) if delay >= 0 => delay,
            _ => return,
        };
        if amount == 0 {
            return;
        }
        if amount < 0 && (context.invincible || !player.game_mode().is_survival_like()) {
            return;
        }

        let min = query_int(context.set, player, "feed-min-hunger")
            .unwrap_or(0)
            .min(20) as i32;
        let max = query_int(context.set, player, "feed-max-hunger")
            .unwrap_or(20)
            .min(20) as i32;

        if player.food_level() >= max && amount > 0 {
            return;
        }

        if delay <= 0 {
            let food = if amount > 0 { max } else { min };
            player.set_food_level(food);
            player.set_saturation(food as f32);
            self.last_feed = Some(context.now);
        } else if seconds_due(self.last_feed, context.now, delay) {
            let food = (player.food_level() + amount as i32).clamp(min, max);
            player.set_food_level(food);
            player.set_saturation(food as f32);
            self.last_feed = Some(context.now);
        }
    }
}

/// The notify-enter handler: broadcasts who entered a NOTIFY region.
pub struct NotifyEntryFlag {
    last: Option<bool>,
}

impl NotifyEntryFlag {
    /// A handler with no previous value.
    pub fn new() -> Self {
        Self { last: None }
    }
}

impl Default for NotifyEntryFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl Handler for NotifyEntryFlag {
    fn name(&self) -> &'static str {
        "NotifyEntryFlag"
    }

    fn initialize(&mut self, context: &mut InitContext<'_>) {
        self.last = query_bool(context.set, context.player, "notify-enter");
    }

    fn on_cross_boundary(&mut self, context: &mut CrossContext<'_>) -> bool {
        if is_same_block(&context.from, &context.to, context.entered, context.exited) {
            return true;
        }
        let current = query_bool(context.to_set, context.player, "notify-enter");
        if current != self.last {
            if current == Some(true) {
                let regions: Vec<&str> = context
                    .to_set
                    .regions()
                    .iter()
                    .map(|region| region.id.as_str())
                    .collect();
                let line = format!(
                    "{} entered NOTIFY region: {}",
                    context.player.name(),
                    regions.join(", ")
                );
                context.player.notify(&line);
            }
            self.last = current;
        }
        true
    }
}

/// The notify-leave handler: broadcasts when a NOTIFY region is left.
pub struct NotifyExitFlag {
    last: Option<bool>,
}

impl NotifyExitFlag {
    /// A handler with no previous value.
    pub fn new() -> Self {
        Self { last: None }
    }
}

impl Default for NotifyExitFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl Handler for NotifyExitFlag {
    fn name(&self) -> &'static str {
        "NotifyExitFlag"
    }

    fn initialize(&mut self, context: &mut InitContext<'_>) {
        self.last = query_bool(context.set, context.player, "notify-leave");
    }

    fn on_cross_boundary(&mut self, context: &mut CrossContext<'_>) -> bool {
        if is_same_block(&context.from, &context.to, context.entered, context.exited) {
            return true;
        }
        let current = query_bool(context.to_set, context.player, "notify-leave");
        if current.is_none() && self.last == Some(true) {
            let line = format!("{} left NOTIFY region", context.player.name());
            context.player.notify(&line);
        }
        self.last = current;
        true
    }
}

/// The entry handler: refuses cancellable movement into an `entry: deny` area.
pub struct EntryFlag {
    last_message: Option<Instant>,
}

impl EntryFlag {
    /// A handler that has not sent a message yet.
    pub fn new() -> Self {
        Self { last_message: None }
    }
}

impl Default for EntryFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl Handler for EntryFlag {
    fn name(&self) -> &'static str {
        "EntryFlag"
    }

    fn on_cross_boundary(&mut self, context: &mut CrossContext<'_>) -> bool {
        let allowed = query_state(context.to_set, context.player, "entry") == Some(State::Allow);
        if !context.bypass && !allowed && context.move_type.is_cancellable() {
            let message = query_text(context.to_set, context.player, "entry-deny-message");
            send_deny_message(context.player, message, &mut self.last_message, context.now);
            return false;
        }
        true
    }
}

/// The exit handler: refuses cancellable movement out of an `exit: deny` area,
/// honouring `exit-via-teleport` and `exit-override`.
pub struct ExitFlag {
    last_value: Option<State>,
    stored_message: Option<String>,
    exit_via_teleport: bool,
    last_message: Option<Instant>,
}

impl ExitFlag {
    /// A handler with no previous value.
    pub fn new() -> Self {
        Self {
            last_value: None,
            stored_message: None,
            exit_via_teleport: false,
            last_message: None,
        }
    }

    fn update(&mut self, set: &dyn ApplicableRegionSet, player: &dyn Player) {
        self.stored_message = query_text(set, player, "exit-deny-message");
        self.exit_via_teleport =
            query_state(set, player, "exit-via-teleport") == Some(State::Allow);
    }

    fn send_message(&mut self, player: &mut dyn Player, now: Instant) {
        let message = self.stored_message.clone();
        send_deny_message(player, message, &mut self.last_message, now);
    }

    fn allowed_state(&self) -> bool {
        self.last_value == Some(State::Allow)
    }
}

impl Default for ExitFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl Handler for ExitFlag {
    fn name(&self) -> &'static str {
        "ExitFlag"
    }

    fn initialize(&mut self, context: &mut InitContext<'_>) {
        self.last_value = query_state(context.set, context.player, "exit");
        let allowed = self.allowed_state();
        if !allowed {
            self.update(context.set, context.player);
        }
    }

    fn on_cross_boundary(&mut self, context: &mut CrossContext<'_>) -> bool {
        if is_same_block(&context.from, &context.to, context.entered, context.exited) {
            return true;
        }
        if context.bypass {
            return true;
        }

        let current = query_state(context.to_set, context.player, "exit");
        let last_allowed = self.allowed_state();
        let allowed = current == Some(State::Allow);

        if current.is_none() && self.last_value.is_some() {
            if !last_allowed
                && context.move_type.is_cancellable()
                && query_bool(context.to_set, context.player, "exit-override") != Some(true)
            {
                self.send_message(context.player, context.now);
                return false;
            }
            self.last_value = None;
            return true;
        }

        if current.is_some() && current != self.last_value {
            if allowed
                && !last_allowed
                && !(context.move_type.is_teleport() && self.exit_via_teleport)
                && context.move_type.is_cancellable()
                && query_bool(context.to_set, context.player, "exit-override") != Some(true)
            {
                self.send_message(context.player, context.now);
                return false;
            }
            self.update(context.to_set, context.player);
            self.last_value = current;
        }
        true
    }
}

/// The farewell handler: sends the last farewell message no longer in effect.
pub struct FarewellFlag {
    last_message_stack: Vec<String>,
    last_title_stack: Vec<String>,
}

impl FarewellFlag {
    /// A handler with empty stacks.
    pub fn new() -> Self {
        Self {
            last_message_stack: Vec::new(),
            last_title_stack: Vec::new(),
        }
    }
}

impl Default for FarewellFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl Handler for FarewellFlag {
    fn name(&self) -> &'static str {
        "FarewellFlag"
    }

    fn initialize(&mut self, context: &mut InitContext<'_>) {
        self.last_message_stack = message_stack(context.set, context.player, "farewell");
        self.last_title_stack = message_stack(context.set, context.player, "farewell-title");
    }

    fn on_cross_boundary(&mut self, context: &mut CrossContext<'_>) -> bool {
        let messages = message_stack(context.to_set, context.player, "farewell");
        if let Some(message) = self
            .last_message_stack
            .iter()
            .find(|message| !messages.contains(message))
        {
            context.player.send_chat(message);
        }
        self.last_message_stack = messages;

        let titles = message_stack(context.to_set, context.player, "farewell-title");
        if let Some(title) = self
            .last_title_stack
            .iter()
            .find(|title| !titles.contains(title))
        {
            context.player.send_title(title);
        }
        self.last_title_stack = titles;
        true
    }
}

/// The greeting handler: sends the first greeting message newly in effect.
pub struct GreetingFlag {
    last_message_stack: Vec<String>,
    last_title_stack: Vec<String>,
}

impl GreetingFlag {
    /// A handler with empty stacks.
    pub fn new() -> Self {
        Self {
            last_message_stack: Vec::new(),
            last_title_stack: Vec::new(),
        }
    }
}

impl Default for GreetingFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl Handler for GreetingFlag {
    fn name(&self) -> &'static str {
        "GreetingFlag"
    }

    fn on_cross_boundary(&mut self, context: &mut CrossContext<'_>) -> bool {
        let messages = message_stack(context.to_set, context.player, "greeting");
        if let Some(message) = messages
            .iter()
            .find(|message| !self.last_message_stack.contains(message))
        {
            context.player.send_chat(message);
        }
        self.last_message_stack = messages;

        let titles = message_stack(context.to_set, context.player, "greeting-title");
        if let Some(title) = titles
            .iter()
            .find(|title| !self.last_title_stack.contains(title))
        {
            context.player.send_title(title);
        }
        self.last_title_stack = titles;
        true
    }
}

/// The game-mode handler: switches mode inside a region and restores it after.
pub struct GameModeFlag {
    last_value: Option<String>,
    original: Option<GameMode>,
    set_mode: Option<GameMode>,
}

impl GameModeFlag {
    /// A handler with no previous value.
    pub fn new() -> Self {
        Self {
            last_value: None,
            original: None,
            set_mode: None,
        }
    }

    fn update(&mut self, player: &mut dyn Player, value: Option<GameMode>, bypass: bool) {
        if !bypass && value.is_some() {
            let value = match value {
                Some(value) => value,
                None => return,
            };
            if player.game_mode() != value {
                if self.original.is_none() {
                    self.original = Some(player.game_mode());
                }
                player.set_game_mode(value);
                self.set_mode = Some(value);
            } else if self.original.is_none() {
                self.original = Some(player.default_game_mode());
            }
        } else if let Some(mode) = self.original.take() {
            player.set_game_mode(mode);
            self.set_mode = None;
        }
    }
}

impl Default for GameModeFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl Handler for GameModeFlag {
    fn name(&self) -> &'static str {
        "GameModeFlag"
    }

    fn initialize(&mut self, context: &mut InitContext<'_>) {
        let value = query_registry(context.set, context.player, "game-mode");
        self.last_value = value.clone();
        let mode = value.as_deref().and_then(GameMode::parse);
        self.update(context.player, mode, context.bypass);
    }

    fn on_cross_boundary(&mut self, context: &mut CrossContext<'_>) -> bool {
        if is_same_block(&context.from, &context.to, context.entered, context.exited) {
            return true;
        }
        let value = query_registry(context.to_set, context.player, "game-mode");
        if value == self.last_value {
            return true;
        }
        let mode = value.as_deref().and_then(GameMode::parse);
        self.update(context.player, mode, context.bypass);
        self.last_value = value;
        true
    }
}

/// The invincibility handler: tracks the `invincible` flag.
pub struct InvincibilityFlag {
    value: Option<State>,
}

impl InvincibilityFlag {
    /// A handler with no previous value.
    pub fn new() -> Self {
        Self { value: None }
    }
}

impl Default for InvincibilityFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl Handler for InvincibilityFlag {
    fn name(&self) -> &'static str {
        "InvincibilityFlag"
    }

    fn initialize(&mut self, context: &mut InitContext<'_>) {
        self.value = query_state(context.set, context.player, "invincible");
    }

    fn on_cross_boundary(&mut self, context: &mut CrossContext<'_>) -> bool {
        if is_same_block(&context.from, &context.to, context.entered, context.exited) {
            return true;
        }
        self.value = query_state(context.to_set, context.player, "invincible");
        true
    }

    fn invincibility(&self, permissions: &dyn PermissionLens) -> Option<State> {
        if self.value == Some(State::Deny) && permissions.has_permission(GOD_OVERRIDE) {
            return None;
        }
        self.value
    }
}

/// The time-lock handler: pins player time and restores the previous offset.
pub struct TimeLockFlag {
    last_value: Option<String>,
    initial_time: i64,
    initial_relative: bool,
}

impl TimeLockFlag {
    /// A handler with no previous value.
    pub fn new() -> Self {
        Self {
            last_value: None,
            initial_time: 0,
            initial_relative: true,
        }
    }

    fn update(player: &mut dyn Player, value: &str) {
        if !is_time_lock(value) {
            return;
        }
        let relative = value.starts_with('+') || value.starts_with('-');
        if let Ok(time) = value.parse::<i64>() {
            player.set_player_time(time, relative);
        }
    }
}

impl Default for TimeLockFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl Handler for TimeLockFlag {
    fn name(&self) -> &'static str {
        "TimeLockFlag"
    }

    fn initialize(&mut self, context: &mut InitContext<'_>) {
        self.initial_relative = context.player.is_player_time_relative();
        self.initial_time = context.player.player_time_offset();
        let value = query_text(context.set, context.player, "time-lock");
        if let Some(value) = value.as_deref() {
            Self::update(context.player, value);
        }
        self.last_value = value;
    }

    fn on_cross_boundary(&mut self, context: &mut CrossContext<'_>) -> bool {
        if is_same_block(&context.from, &context.to, context.entered, context.exited) {
            return true;
        }
        let current = query_text(context.to_set, context.player, "time-lock");
        if current == self.last_value {
            return true;
        }
        if self.last_value.is_none() {
            self.initial_relative = context.player.is_player_time_relative();
            self.initial_time = context.player.player_time_offset();
        }
        match current.as_deref() {
            Some(value) => Self::update(context.player, value),
            None => {
                context
                    .player
                    .set_player_time(self.initial_time, self.initial_relative);
                self.initial_time = 0;
                self.initial_relative = true;
            }
        }
        self.last_value = current;
        true
    }
}

fn is_time_lock(value: &str) -> bool {
    let digits = value
        .strip_prefix('+')
        .or_else(|| value.strip_prefix('-'))
        .unwrap_or(value);
    !digits.is_empty() && digits.chars().all(|character| character.is_ascii_digit())
}

/// The weather-lock handler: pins player weather and restores it after.
pub struct WeatherLockFlag {
    last_value: Option<String>,
    initial: Option<Weather>,
}

impl WeatherLockFlag {
    /// A handler with no previous value.
    pub fn new() -> Self {
        Self {
            last_value: None,
            initial: None,
        }
    }
}

impl Default for WeatherLockFlag {
    fn default() -> Self {
        Self::new()
    }
}

impl Handler for WeatherLockFlag {
    fn name(&self) -> &'static str {
        "WeatherLockFlag"
    }

    fn initialize(&mut self, context: &mut InitContext<'_>) {
        self.initial = context.player.player_weather();
        let value = query_registry(context.set, context.player, "weather-lock");
        if let Some(weather) = value.as_deref().and_then(Weather::parse) {
            context.player.set_player_weather(weather);
        }
        self.last_value = value;
    }

    fn on_cross_boundary(&mut self, context: &mut CrossContext<'_>) -> bool {
        if is_same_block(&context.from, &context.to, context.entered, context.exited) {
            return true;
        }
        let current = query_registry(context.to_set, context.player, "weather-lock");
        if current == self.last_value {
            return true;
        }
        match current.as_deref().and_then(Weather::parse) {
            Some(weather) => {
                if self.last_value.is_none() {
                    self.initial = context.player.player_weather();
                }
                context.player.set_player_weather(weather);
            }
            None => match self.initial.take() {
                Some(weather) => context.player.set_player_weather(weather),
                None => context.player.reset_player_weather(),
            },
        }
        self.last_value = current;
        true
    }
}

/// Session-wide god mode.
pub struct GodMode {
    enabled: bool,
}

impl GodMode {
    /// God mode off.
    pub fn new() -> Self {
        Self { enabled: false }
    }
}

impl Default for GodMode {
    fn default() -> Self {
        Self::new()
    }
}

impl Handler for GodMode {
    fn name(&self) -> &'static str {
        "GodMode"
    }

    fn invincibility(&self, _permissions: &dyn PermissionLens) -> Option<State> {
        if self.enabled {
            Some(State::Allow)
        } else {
            None
        }
    }

    fn is_god_mode_handler(&self) -> bool {
        true
    }

    fn god_mode(&self) -> bool {
        self.enabled
    }

    fn set_god_mode(&mut self, value: bool) {
        self.enabled = value;
    }
}

/// Session-wide water breathing.
pub struct WaterBreathing {
    enabled: bool,
}

impl WaterBreathing {
    /// Water breathing off.
    pub fn new() -> Self {
        Self { enabled: false }
    }
}

impl Default for WaterBreathing {
    fn default() -> Self {
        Self::new()
    }
}

impl Handler for WaterBreathing {
    fn name(&self) -> &'static str {
        "WaterBreathing"
    }

    fn is_water_breathing_handler(&self) -> bool {
        true
    }

    fn water_breathing(&self) -> bool {
        self.enabled
    }

    fn set_water_breathing(&mut self, value: bool) {
        self.enabled = value;
    }
}

/// The default handler factory list, exposed so tests can assert the order.
pub fn default_factories() -> [HandlerFactory; 14] {
    [
        heal_factory,
        feed_factory,
        notify_entry_factory,
        notify_exit_factory,
        entry_factory,
        exit_factory,
        farewell_factory,
        greeting_factory,
        game_mode_factory,
        invincibility_factory,
        time_lock_factory,
        weather_lock_factory,
        god_mode_factory,
        water_breathing_factory,
    ]
}

/// Factory for [`HealFlag`].
pub fn heal_factory() -> Box<dyn Handler> {
    Box::new(HealFlag::new())
}
/// Factory for [`FeedFlag`].
pub fn feed_factory() -> Box<dyn Handler> {
    Box::new(FeedFlag::new())
}
/// Factory for [`NotifyEntryFlag`].
pub fn notify_entry_factory() -> Box<dyn Handler> {
    Box::new(NotifyEntryFlag::new())
}
/// Factory for [`NotifyExitFlag`].
pub fn notify_exit_factory() -> Box<dyn Handler> {
    Box::new(NotifyExitFlag::new())
}
/// Factory for [`EntryFlag`].
pub fn entry_factory() -> Box<dyn Handler> {
    Box::new(EntryFlag::new())
}
/// Factory for [`ExitFlag`].
pub fn exit_factory() -> Box<dyn Handler> {
    Box::new(ExitFlag::new())
}
/// Factory for [`FarewellFlag`].
pub fn farewell_factory() -> Box<dyn Handler> {
    Box::new(FarewellFlag::new())
}
/// Factory for [`GreetingFlag`].
pub fn greeting_factory() -> Box<dyn Handler> {
    Box::new(GreetingFlag::new())
}
/// Factory for [`GameModeFlag`].
pub fn game_mode_factory() -> Box<dyn Handler> {
    Box::new(GameModeFlag::new())
}
/// Factory for [`InvincibilityFlag`].
pub fn invincibility_factory() -> Box<dyn Handler> {
    Box::new(InvincibilityFlag::new())
}
/// Factory for [`TimeLockFlag`].
pub fn time_lock_factory() -> Box<dyn Handler> {
    Box::new(TimeLockFlag::new())
}
/// Factory for [`WeatherLockFlag`].
pub fn weather_lock_factory() -> Box<dyn Handler> {
    Box::new(WeatherLockFlag::new())
}
/// Factory for [`GodMode`].
pub fn god_mode_factory() -> Box<dyn Handler> {
    Box::new(GodMode::new())
}
/// Factory for [`WaterBreathing`].
pub fn water_breathing_factory() -> Box<dyn Handler> {
    Box::new(WaterBreathing::new())
}
