//! `/rg` node plus `define`, `redefine`, `claim`, `remove`, `load` and `save`.
//!
//! Owner: lane **W3-A**. Registered in `command/mod.rs` by the crate
//! author; this file is the only place its behaviour lives.
//!
//! The `/rg` node itself is the dispatcher: it takes the raw remainder of the
//! command line, resolves the leaf by root or alias and only then tokenises the
//! leaf's own letter flags. Doing it the other way round would reject
//! `define -g` at the node.

use crate::command::Args;
use crate::command::{
    Command, CommandHost, CommandIndex, CommandSpec, Reply, admin, debug, flag, general, hierarchy,
    inspect, members,
};
use crate::error::{Error, Result};
use crate::ids::RegionId;
use crate::region::{Region, Shape};

/// The primary name of the group node.
pub const REGION_ROOT: &str = "region";

/// Every name the group node answers to.
pub const REGION_ALIASES: &[&str] = &["region", "regions", "rg"];

static DEFINE_SPEC: CommandSpec = CommandSpec {
    root: "define",
    aliases: &["define", "def", "d", "create"],
    usage: "[-w <world>] <id> [<owner1> [<owner2> [<owners...>]]]",
    letter_flags: "ngw:",
    permission: "worldguard.region.define",
    min_args: 1,
    max_args: None,
    description: "Defines a region",
};

static REDEFINE_SPEC: CommandSpec = CommandSpec {
    root: "redefine",
    aliases: &["redefine", "update", "move"],
    usage: "[-w <world>] <id>",
    letter_flags: "gw:",
    permission: "worldguard.region.redefine.<own|member>.<id>",
    min_args: 1,
    max_args: Some(1),
    description: "Re-defines the shape of a region",
};

static CLAIM_SPEC: CommandSpec = CommandSpec {
    root: "claim",
    aliases: &["claim"],
    usage: "<id>",
    letter_flags: "",
    permission: "worldguard.region.claim",
    min_args: 1,
    max_args: Some(1),
    description: "Claim a region",
};

static REMOVE_SPEC: CommandSpec = CommandSpec {
    root: "remove",
    aliases: &["remove", "delete", "del", "rem"],
    usage: "<id>",
    letter_flags: "fuw:",
    permission: "worldguard.region.remove.<own|member>.<id>",
    min_args: 1,
    max_args: Some(1),
    description: "Remove a region",
};

struct Define;
struct Redefine;
struct Claim;
struct Remove;

impl Command for Define {
    fn spec(&self) -> &'static CommandSpec {
        &DEFINE_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        if !host.may("define", None) {
            return Err(Error::PermissionDenied {
                node: DEFINE_SPEC.permission.to_owned(),
            });
        }
        let id = RegionId::new(args.require(0, "a region id")?)?;
        if id.is_global() {
            return Err(Error::InvalidRegionId {
                id: id.as_str().to_owned(),
            });
        }
        if host.region(id.as_str()).is_some() {
            return Err(Error::DuplicateRegion(id));
        }

        let shape = if args.has('g') {
            Shape::Global
        } else {
            host.selection()
                .ok_or_else(|| Error::Usage(selection_help().to_owned()))?
        };
        let mut region = Region::new(id.clone(), shape);
        // Upstream `-n` only changes name/UUID resolution; both forms end up in
        // the same owner domain once resolved.
        for name in args.positional().iter().skip(1) {
            region.owners.players.insert(name.to_ascii_lowercase());
        }
        host.add_region(region)?;

        let mut lines = vec![format!("A new region has been made named '{id}'.")];
        if host.region_ids().len() <= 2 {
            lines.push(format!(
                "(This region is NOW PROTECTED from modification from others. Don't want that? Use /rg flag {id} passthrough allow)"
            ));
        }
        Ok(Reply::lines(lines))
    }
}

impl Command for Redefine {
    fn spec(&self) -> &'static CommandSpec {
        &REDEFINE_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        let id = RegionId::new(args.require(0, "a region id")?)?;
        let existing = host
            .region(id.as_str())
            .cloned()
            .ok_or_else(|| Error::UnknownRegion(id.clone()))?;
        if !host.may("redefine", Some(&existing)) {
            return Err(Error::PermissionDenied {
                node: REDEFINE_SPEC.permission.to_owned(),
            });
        }

        let shape = if args.has('g') {
            Shape::Global
        } else {
            host.selection()
                .ok_or_else(|| Error::Usage(selection_help().to_owned()))?
        };
        let mut region = Region::new(id.clone(), shape);
        region.priority = existing.priority;
        region.parent = existing.parent;
        region.flags = existing.flags;
        region.groups = existing.groups;
        region.owners = existing.owners;
        region.members = existing.members;
        host.update_region(region)?;
        Ok(Reply::line(format!(
            "Region '{id}' has been updated with a new area."
        )))
    }
}

impl Command for Claim {
    fn spec(&self) -> &'static CommandSpec {
        &CLAIM_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        if !host.actor_is_player() {
            return Err(Error::Usage(
                "This command must be run by a player.".to_owned(),
            ));
        }
        if !host.may("claim", None) {
            return Err(Error::PermissionDenied {
                node: CLAIM_SPEC.permission.to_owned(),
            });
        }
        let id = RegionId::new(args.require(0, "a region id")?)?;
        if id.is_global() {
            return Err(Error::InvalidRegionId {
                id: id.as_str().to_owned(),
            });
        }
        if host.region(id.as_str()).is_some() {
            return Err(Error::DuplicateRegion(id));
        }

        let shape = host
            .selection()
            .ok_or_else(|| Error::Usage(selection_help().to_owned()))?;
        if !matches!(shape, Shape::Cuboid { .. }) {
            return Err(Error::Usage(
                "Polygons are currently not supported for /rg claim.".to_owned(),
            ));
        }

        let actor = host.actor_name().to_ascii_lowercase();
        let config = host.config().clone();
        let owned = owned_region_count(host, &actor);
        if config.max_region_count_per_player >= 0
            && owned >= config.max_region_count_per_player as usize
        {
            return Err(Error::Limit(
                "You own too many regions, delete one first to claim a new one.".to_owned(),
            ));
        }

        let mut overlaps = Vec::new();
        for region in all_regions(host) {
            if region.is_physical() && region.shape.intersects(&shape) {
                overlaps.push(region);
            }
        }
        if overlaps.is_empty() {
            if config.claim_only_inside_existing_regions {
                return Err(Error::Limit(
                    "You may only claim regions inside existing regions that you or your group own."
                        .to_owned(),
                ));
            }
        } else if overlaps
            .iter()
            .any(|region| !region.owners.contains_player(&actor))
        {
            return Err(Error::Limit(
                "This region overlaps with someone else's region.".to_owned(),
            ));
        }

        let claim_volume = volume_of(&shape);
        if config.max_claim_volume >= 0 && claim_volume > config.max_claim_volume as u64 {
            return Err(Error::Limit(format!(
                "This region is too large to claim. Max. volume: {}, your volume: {claim_volume}",
                config.max_claim_volume
            )));
        }

        let mut region = Region::new(id.clone(), shape);
        if !config.set_parent_on_claim.is_empty() {
            let template = RegionId::new(&config.set_parent_on_claim)?;
            if host.region(template.as_str()).is_some() {
                region.parent = Some(template);
            }
        }
        region.owners.players.insert(actor);
        host.add_region(region)?;
        Ok(Reply::line(format!(
            "A new region has been claimed named '{id}'."
        )))
    }
}

impl Command for Remove {
    fn spec(&self) -> &'static CommandSpec {
        &REMOVE_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        let id = RegionId::new(args.require(0, "a region id")?)?;
        let existing = host
            .region(id.as_str())
            .cloned()
            .ok_or_else(|| Error::UnknownRegion(id.clone()))?;
        if !host.may("remove", Some(&existing)) {
            return Err(Error::PermissionDenied {
                node: REMOVE_SPEC.permission.to_owned(),
            });
        }
        if args.has('f') && args.has('u') {
            return Err(Error::Usage(
                "You cannot use both -u (unset parent) and -f (remove children) together."
                    .to_owned(),
            ));
        }

        let children = children_of(host, &id);
        if !args.has('f') && !args.has('u') && !children.is_empty() {
            return Err(Error::Usage(format!(
                "The region '{id}' has child regions. Use -f to force removal of children or -u to unset the parent value of these children."
            )));
        }

        let removed = host.remove_region(id.as_str(), args.has('u'))?;
        let ids: Vec<String> = std::iter::once(id)
            .chain(removed.into_iter().map(|region| region.id))
            .map(|region| region.to_string())
            .collect();
        Ok(Reply::line(format!(
            "Successfully removed {}.",
            ids.join(", ")
        )))
    }
}

static DEFINE_COMMAND: Define = Define;
static REDEFINE_COMMAND: Redefine = Redefine;
static CLAIM_COMMAND: Claim = Claim;
static REMOVE_COMMAND: Remove = Remove;
static COMMANDS: [&'static dyn Command; 4] = [
    &DEFINE_COMMAND,
    &REDEFINE_COMMAND,
    &CLAIM_COMMAND,
    &REMOVE_COMMAND,
];

/// Every command this lane owns.
pub fn commands() -> &'static [&'static dyn Command] {
    &COMMANDS
}

/// Every `/rg` leaf, keyed by root and alias.
pub fn region_commands() -> CommandIndex {
    let mut all: Vec<&'static dyn Command> = Vec::new();
    all.extend_from_slice(commands());
    all.extend_from_slice(inspect::commands());
    all.extend_from_slice(flag::commands());
    all.extend_from_slice(hierarchy::commands());
    all.extend_from_slice(members::commands());
    all.extend_from_slice(admin::commands());
    all.extend_from_slice(general::commands());
    all.extend_from_slice(debug::commands());
    CommandIndex::build(all)
}

/// Parse and run one `/rg` line (the text after `/rg`).
pub fn dispatch(input: &str, host: &mut dyn CommandHost) -> Result<Reply> {
    let input = input.trim();
    let (name, rest) = match input.split_once(char::is_whitespace) {
        Some((name, rest)) => (name, rest.trim_start()),
        None => (input, ""),
    };
    let index = region_commands();
    if name.is_empty() || name.eq_ignore_ascii_case("help") {
        return Ok(help(&index));
    }

    let command = index
        .get(name)
        .ok_or_else(|| Error::Usage(format!("Unknown /rg command '{name}'. Try /rg help.")))?;
    let spec = command.spec();
    let args = Args::parse(rest, spec.letter_flags)?;
    if spec.letter_flags.contains('w') {
        match args.value('w') {
            Some(world) => host.use_world(world)?,
            None if !host.actor_is_player() => {
                return Err(Error::Usage(
                    "Please specify the world with -w world_name.".to_owned(),
                ));
            }
            None => {}
        }
    }
    spec.check_arity(&args)?;
    command.run(&args, host)
}

/// The `/rg` help text, listing every leaf and its usage.
pub fn help(index: &CommandIndex) -> Reply {
    let mut lines: Vec<String> = Vec::new();
    lines.push("Region commands:".to_owned());
    for command in index.all() {
        let spec = command.spec();
        let usage = if spec.usage.is_empty() {
            format!("/rg {}", spec.root)
        } else {
            format!("/rg {} {}", spec.root, spec.usage)
        };
        lines.push(format!("{usage} - {}", spec.description));
    }
    Reply::lines(lines)
}

fn all_regions(host: &dyn CommandHost) -> Vec<Region> {
    host.region_ids()
        .into_iter()
        .filter_map(|id| host.region(id.as_str()).cloned())
        .collect()
}

fn owned_region_count(host: &dyn CommandHost, actor: &str) -> usize {
    all_regions(host)
        .iter()
        .filter(|region| region.owners.contains_player(actor))
        .count()
}

fn children_of(host: &dyn CommandHost, parent: &RegionId) -> Vec<RegionId> {
    all_regions(host)
        .into_iter()
        .filter(|region| region.parent.as_ref() == Some(parent))
        .map(|region| region.id)
        .collect()
}

fn volume_of(shape: &Shape) -> u64 {
    match shape {
        Shape::Cuboid { min, max } => {
            let x = (max.x as i64 - min.x as i64 + 1).max(0) as u64;
            let y = (max.y as i64 - min.y as i64 + 1).max(0) as u64;
            let z = (max.z as i64 - min.z as i64 + 1).max(0) as u64;
            x.saturating_mul(y).saturating_mul(z)
        }
        Shape::Poly2d {
            points,
            min_y,
            max_y,
        } => polygon_area(points) * ((*max_y as i64 - *min_y as i64 + 1).max(0) as u64),
        Shape::Global => 0,
    }
}

fn polygon_area(points: &[crate::geom::IVec2]) -> u64 {
    let mut twice = 0i64;
    for index in 0..points.len() {
        let a = points[index];
        let b = points[(index + 1) % points.len()];
        twice += a.x as i64 * b.y as i64 - b.x as i64 * a.y as i64;
    }
    (twice.unsigned_abs() / 2).max(1)
}

fn selection_help() -> &'static str {
    "Please select an area first. Use WorldEdit to make a selection! (see: https://worldedit.enginehub.org/en/latest/usage/regions/selections/)."
}
