//! The command surface: specs, parsing and the host commands talk to.
//!
//! Owner: **ARCH**, frozen. Every `/rg` leaf is a [`Command`] with a
//! [`CommandSpec`] carrying its upstream root, aliases, usage, letter flags,
//! permission node and arity.
//!
//! Commands never touch the engine directly. They go through [`CommandHost`],
//! which is the single seam between the command surface and everything else.
//! That is what makes 43 commands testable against a fake host, and what lets
//! six command lanes edit six files with no shared state.
//!
//! Adding a method to [`CommandHost`] is an ARCH commit: it changes the seam for
//! every command lane at once.

pub mod admin;
pub mod args;
pub mod debug;
pub mod flag;
pub mod general;
pub mod hierarchy;
pub mod inspect;
pub mod lifecycle;
pub mod members;

pub use args::Args;

use std::collections::BTreeMap;

use crate::config::WorldConfig;
use crate::error::Result;
use crate::geom::BlockPos;
use crate::ids::{RegionId, WorldId};
use crate::query::ApplicableRegionSet;
use crate::region::{Region, Shape};

/// What a command prints.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    /// Lines of feedback, in order.
    pub lines: Vec<String>,
}

impl Reply {
    /// One line.
    pub fn line(text: impl Into<String>) -> Self {
        Self {
            lines: vec![text.into()],
        }
    }

    /// Several lines.
    pub fn lines(lines: impl IntoIterator<Item = String>) -> Self {
        Self {
            lines: lines.into_iter().collect(),
        }
    }

    /// An empty reply.
    pub fn empty() -> Self {
        Self::default()
    }
}

/// Static metadata for one command, mirroring the upstream `@Command`
/// annotation field for field.
#[derive(Clone, Copy, Debug)]
pub struct CommandSpec {
    /// The primary name, without the leading slash or the `/rg` prefix.
    pub root: &'static str,
    /// Everything else that resolves here, including the root itself when the
    /// upstream annotation lists it twice.
    pub aliases: &'static [&'static str],
    /// The usage line minus the command name.
    pub usage: &'static str,
    /// Letter flags, in `Args` notation (`"g:w:eh:"`).
    pub letter_flags: &'static str,
    /// The permission node, with `<id>` standing in for the region id.
    pub permission: &'static str,
    /// Minimum positional arguments.
    pub min_args: usize,
    /// Maximum positional arguments, `None` for unbounded.
    pub max_args: Option<usize>,
    /// One-line description, as shown by `/rg` help.
    pub description: &'static str,
}

impl CommandSpec {
    /// Whether `name` is this command's root or one of its aliases.
    pub fn matches(&self, name: &str) -> bool {
        self.root.eq_ignore_ascii_case(name)
            || self
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(name))
    }

    /// Check the positional argument count.
    pub fn check_arity(&self, args: &Args) -> Result<()> {
        if args.len() < self.min_args {
            return Err(crate::error::Error::Usage(format!(
                "Usage: /rg {} {}",
                self.root, self.usage
            )));
        }
        if let Some(max) = self.max_args
            && args.len() > max
        {
            return Err(crate::error::Error::Usage(format!(
                "Usage: /rg {} {}",
                self.root, self.usage
            )));
        }
        Ok(())
    }
}

/// One command.
pub trait Command: Send + Sync {
    /// The static metadata.
    fn spec(&self) -> &'static CommandSpec;

    /// Run it.
    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply>;
}

/// Everything a command is allowed to touch.
///
/// Text in, text out: commands never parse a flag value or resolve a query
/// themselves, so the same command works against the real engine and against a
/// fake in a unit test.
pub trait CommandHost {
    /// The world the command applies to.
    fn world(&self) -> &WorldId;

    /// Whether a world with this name exists, for `-w`.
    fn world_exists(&self, name: &str) -> bool;

    /// Switch the working world for the rest of the command, for `-w`.
    fn use_world(&mut self, name: &str) -> Result<()>;

    /// The sender's name.
    fn actor_name(&self) -> &str;

    /// Whether the sender is a player (rather than the console).
    fn actor_is_player(&self) -> bool;

    /// The sender's block position, if it has one.
    fn actor_position(&self) -> Option<BlockPos>;

    /// Whether the sender may perform an action on a region.
    ///
    /// `action` is the bare upstream verb (`"define"`, `"flag"`, `"remove"`,
    /// `"setpriority"`, …); the host applies the `.own.<id>` / `.member.<id>`
    /// pattern and the non-player bypass.
    fn may(&self, action: &str, region: Option<&Region>) -> bool;

    /// Whether the sender may set this specific flag (and value) on a region.
    fn may_set_flag(&self, region: &Region, flag: &str, value: Option<&str>) -> bool;

    /// The world configuration.
    fn config(&self) -> &WorldConfig;

    /// A region by id, in the current world.
    fn region(&self, id: &str) -> Option<&Region>;

    /// Every region id in the current world.
    fn region_ids(&self) -> Vec<RegionId>;

    /// Insert a new region.
    fn add_region(&mut self, region: Region) -> Result<()>;

    /// Replace an existing region's shape and metadata.
    fn update_region(&mut self, region: Region) -> Result<()>;

    /// Remove a region; `unload_children` clears children's parent instead of
    /// deleting them.
    fn remove_region(&mut self, id: &str, unload_children: bool) -> Result<Vec<Region>>;

    /// Set a flag from raw user input, returning the rendered value.
    ///
    /// `value == None` clears the flag and its group, matching upstream's
    /// "no value, no -g" branch.
    fn set_flag(
        &mut self,
        id: &str,
        flag: &str,
        value: Option<&str>,
        group: Option<&str>,
    ) -> Result<String>;

    /// Set the priority of a region.
    fn set_priority(&mut self, id: &str, priority: i32) -> Result<()>;

    /// Set (or clear) the parent of a region.
    fn set_parent(&mut self, id: &str, parent: Option<&str>) -> Result<()>;

    /// Add names as owners (`owners = true`) or members.
    fn add_domains(&mut self, id: &str, owners: bool, names: &[String]) -> Result<()>;

    /// Remove names from owners (`owners = true`) or members.
    fn remove_domains(&mut self, id: &str, owners: bool, names: &[String]) -> Result<()>;

    /// Query the region set at a position.
    fn query_at(&self, pos: BlockPos) -> Box<dyn ApplicableRegionSet + '_>;

    /// The sender's current selection, if it is a shape a region can take.
    fn selection(&self) -> Option<Shape>;

    /// Replace the sender's selection, for `/rg select`.
    fn set_selection(&mut self, shape: &Shape) -> Result<()>;

    /// Move the sender to a block position, for `/rg teleport`.
    fn teleport(&mut self, pos: BlockPos);

    /// Whether the sender currently bypasses regions.
    fn bypass(&self) -> bool;

    /// Toggle bypass and return the new state.
    fn toggle_bypass(&mut self) -> Result<bool>;

    /// Reload the current world's region store.
    fn load(&mut self) -> Result<()>;

    /// Persist the current world's region store.
    fn save(&mut self) -> Result<()>;

    /// Flag metadata, for name matching and completion: `(name, takes a group)`.
    fn flags(&self) -> &'static [(&'static str, bool)];

    /// Send a line to the sender immediately, for long-running commands.
    fn tell(&mut self, text: &str);
}

/// The registry of commands, keyed by the name a user types.
#[derive(Default)]
pub struct CommandIndex {
    commands: Vec<&'static dyn Command>,
    by_name: BTreeMap<String, usize>,
}

impl CommandIndex {
    /// Build an index from every command in the crate.
    pub fn build(commands: impl IntoIterator<Item = &'static dyn Command>) -> Self {
        let commands: Vec<_> = commands.into_iter().collect();
        let mut by_name = BTreeMap::new();
        for (index, command) in commands.iter().enumerate() {
            let spec = command.spec();
            for name in std::iter::once(spec.root).chain(spec.aliases.iter().copied()) {
                by_name.insert(name.to_ascii_lowercase(), index);
            }
        }
        Self { commands, by_name }
    }

    /// Look a command up by root or alias.
    pub fn get(&self, name: &str) -> Option<&'static dyn Command> {
        self.by_name
            .get(&name.to_ascii_lowercase())
            .map(|index| self.commands[*index])
    }

    /// Every command, in declaration order.
    pub fn all(&self) -> &[&'static dyn Command] {
        &self.commands
    }

    /// Every name that resolves, sorted, for tab completion.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.by_name.keys().map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static DEFINE: CommandSpec = CommandSpec {
        root: "define",
        aliases: &["define", "def", "d", "create"],
        usage: "[-w <world>] <id> [<owner1> …]",
        letter_flags: "ngw:",
        permission: "worldguard.region.define",
        min_args: 1,
        max_args: None,
        description: "Defines a region",
    };

    struct Define;

    impl Command for Define {
        fn spec(&self) -> &'static CommandSpec {
            &DEFINE
        }

        fn run(&self, args: &Args, _host: &mut dyn CommandHost) -> Result<Reply> {
            Ok(Reply::line(format!(
                "define {}",
                args.require(0, "a region id")?
            )))
        }
    }

    #[test]
    fn specs_match_roots_and_aliases() {
        assert!(DEFINE.matches("define"));
        assert!(DEFINE.matches("DEF"));
        assert!(DEFINE.matches("create"));
        assert!(!DEFINE.matches("redefine"));
    }

    #[test]
    fn arity_is_enforced_with_the_usage_line() {
        let none = Args::parse("", "ngw:").unwrap();
        let error = DEFINE.check_arity(&none).unwrap_err();
        assert!(error.to_string().contains("/rg define"), "{error}");

        let one = Args::parse("spawn", "ngw:").unwrap();
        assert!(DEFINE.check_arity(&one).is_ok());
    }

    #[test]
    fn an_index_resolves_every_name_once() {
        static DEFINE_CMD: Define = Define;
        let index = CommandIndex::build([&DEFINE_CMD as &'static dyn Command]);
        for name in ["define", "def", "d", "create"] {
            assert!(index.get(name).is_some(), "{name} should resolve");
        }
        assert!(index.get("redefine").is_none());
        let names: Vec<_> = index.names().collect();
        assert_eq!(names, ["create", "d", "def", "define"]);
    }
}
