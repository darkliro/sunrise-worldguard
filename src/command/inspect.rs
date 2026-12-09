//! `select`, `info`, `list` and `teleport`.
//!
//! Owner: lane **W3-B**. Registered in `command/mod.rs` by the crate
//! author; this file is the only place its behaviour lives.

use crate::command::{Args, Command, CommandHost, CommandSpec, Reply};
use crate::error::{Error, Result};
use crate::flag::state::FlagValue;
use crate::ids::{GLOBAL_REGION_ID, RegionId};
use crate::region::{Region, Shape};

static SELECT_SPEC: CommandSpec = CommandSpec {
    root: "select",
    aliases: &["select", "sel", "s"],
    usage: "[-w <world>] [id]",
    letter_flags: "w:",
    permission: "worldguard.region.select.<own|member>.<id>",
    min_args: 0,
    max_args: Some(1),
    description: "Load a region as a WorldEdit selection",
};

static INFO_SPEC: CommandSpec = CommandSpec {
    root: "info",
    aliases: &["info", "i"],
    usage: "[id]",
    letter_flags: "usw:",
    permission: "worldguard.region.info.<own|member>.<id>",
    min_args: 0,
    max_args: Some(1),
    description: "Get information about a region",
};

static LIST_SPEC: CommandSpec = CommandSpec {
    root: "list",
    aliases: &["list"],
    usage: "[-w world] [-p owner [-n]] [-s] [-i filter] [page]",
    letter_flags: "np:w:i:s",
    permission: "worldguard.region.list",
    min_args: 0,
    max_args: Some(1),
    description: "Get a list of regions",
};

static TELEPORT_SPEC: CommandSpec = CommandSpec {
    root: "teleport",
    aliases: &["teleport", "tp"],
    usage: "[-w world] [-c|s] <id>",
    letter_flags: "csw:",
    permission: "worldguard.region.teleport.<own|member>.<id>",
    min_args: 1,
    max_args: Some(1),
    description: "Teleports you to the location associated with the region.",
};

/// How many region entries one `/rg list` page holds.
const PAGE_SIZE: usize = 10;

struct Select;
struct Info;
struct List;
struct Teleport;

impl Command for Select {
    fn spec(&self) -> &'static CommandSpec {
        &SELECT_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        let region = match args.get(0) {
            Some(raw) => {
                let id = RegionId::new(raw)?;
                if id.is_global() {
                    return Err(Error::InvalidRegionId {
                        id: id.as_str().to_owned(),
                    });
                }
                host.region(id.as_str())
                    .cloned()
                    .ok_or(Error::UnknownRegion(id))?
            }
            None => standing_region(host, false)?,
        };
        if !host.may("select", Some(&region)) {
            return Err(Error::PermissionDenied {
                node: SELECT_SPEC.permission.to_owned(),
            });
        }
        if matches!(region.shape, Shape::Global) {
            return Err(Error::Usage(
                "Can't select that region! The region type 'global' can't be selected.".to_owned(),
            ));
        }
        host.set_selection(&region.shape)?;
        Ok(Reply::line(format!(
            "Region selected as {}",
            region.region_type()
        )))
    }
}

impl Command for Info {
    fn spec(&self) -> &'static CommandSpec {
        &INFO_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        let region = match args.get(0) {
            Some(raw) => {
                let id = RegionId::new(raw)?;
                match host.region(id.as_str()) {
                    Some(region) => region.clone(),
                    None if id.is_global() => {
                        let global = Region::global();
                        host.add_region(global.clone())?;
                        global
                    }
                    None => return Err(Error::UnknownRegion(id)),
                }
            }
            None => standing_region(host, true)?,
        };
        if !host.may("info", Some(&region)) {
            return Err(Error::PermissionDenied {
                node: INFO_SPEC.permission.to_owned(),
            });
        }
        if args.has('s') {
            if !host.may("select", Some(&region)) {
                return Err(Error::PermissionDenied {
                    node: "worldguard.region.select.<own|member>.<id>".to_owned(),
                });
            }
            if !matches!(region.shape, Shape::Global) {
                host.set_selection(&region.shape)?;
            }
        }
        if args.has('u') {
            // Upstream -u skips profile/DNS lookups; this host only ever has
            // names, so the flag is accepted without a different rendering.
        }

        let mut lines = Vec::new();
        lines.push(format!("Region: {}", region.id));
        lines.push(format!("Type: {}", region.region_type()));
        lines.push(format!("Priority: {}", region.priority));
        lines.push(format!(
            "Parent: {}",
            region
                .parent
                .as_ref()
                .map(RegionId::as_str)
                .unwrap_or("(none)")
        ));
        let children: Vec<String> = host
            .region_ids()
            .into_iter()
            .filter(|id| {
                host.region(id.as_str())
                    .is_some_and(|candidate| candidate.parent.as_ref() == Some(&region.id))
            })
            .map(|id| id.to_string())
            .collect();
        lines.push(format!(
            "Children: {}",
            if children.is_empty() {
                "(none)".to_owned()
            } else {
                children.join(", ")
            }
        ));
        lines.push(format!(
            "Owners: {}",
            if region.owners.players.is_empty() {
                "(none)".to_owned()
            } else {
                region
                    .owners
                    .players
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        ));
        lines.push(format!(
            "Members: {}",
            if region.members.players.is_empty() {
                "(none)".to_owned()
            } else {
                region
                    .members
                    .players
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        ));
        match region.bounds() {
            Some(bounds) => {
                lines.push(format!(
                    "Bounds: ({}, {}, {}) - ({}, {}, {})",
                    bounds.min.x,
                    bounds.min.y,
                    bounds.min.z,
                    bounds.max.x,
                    bounds.max.y,
                    bounds.max.z
                ));
                lines.push(format!("Volume: {}", region.volume()));
            }
            None => lines.push("Bounds: (global)".to_owned()),
        }
        if region.flags.is_empty() {
            lines.push("Flags: (none)".to_owned());
        } else {
            let flags: Vec<String> = region
                .flags
                .iter()
                .map(|(name, value)| format!("{name}={}", crate::flag::marshal(value)))
                .collect();
            lines.push(format!("Flags: {}", flags.join(", ")));
        }
        if args.has('s') {
            lines.push(format!("Region selected as {}", region.region_type()));
        }
        Ok(Reply::lines(lines))
    }
}

impl Command for List {
    fn spec(&self) -> &'static CommandSpec {
        &LIST_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        if !host.may("list", None) {
            return Err(Error::PermissionDenied {
                node: LIST_SPEC.permission.to_owned(),
            });
        }
        let page = match args.get(0) {
            Some(raw) => raw
                .parse::<usize>()
                .map_err(|_| Error::Usage(format!("'{raw}' is not a page number")))?,
            None => 1,
        };
        let page = page.max(1);
        if args.has('n') && !args.has('p') {
            return Err(Error::Usage("The -n flag needs -p <owner>.".to_owned()));
        }

        let filter = args.value('i').map(str::to_ascii_lowercase);
        let owner = args.value('p').map(str::to_ascii_lowercase);
        let selection = if args.has('s') {
            Some(
                host.selection()
                    .ok_or_else(|| Error::Usage(selection_help().to_owned()))?,
            )
        } else {
            None
        };

        let mut entries: Vec<Region> = host
            .region_ids()
            .into_iter()
            .filter(|id| !id.is_global())
            .filter_map(|id| host.region(id.as_str()).cloned())
            .filter(|region| {
                owner
                    .as_deref()
                    .is_none_or(|name| region.owners.contains_player(name))
            })
            .filter(|region| {
                filter
                    .as_deref()
                    .is_none_or(|filter| region.id.as_str().contains(filter))
            })
            .filter(|region| {
                selection
                    .as_ref()
                    .is_none_or(|shape| region.shape.intersects(shape))
            })
            .collect();
        entries.sort_by(|a, b| a.id.cmp(&b.id));

        if entries.is_empty() {
            return Ok(Reply::line("No regions found."));
        }
        let pages = entries.len().div_ceil(PAGE_SIZE);
        if page > pages {
            return Ok(Reply::line(format!(
                "No regions on page {page}; there are {pages} page(s)."
            )));
        }
        let start = (page - 1) * PAGE_SIZE;
        let mut lines = vec![format!("Regions (page {page}/{pages}):")];
        for region in entries.into_iter().skip(start).take(PAGE_SIZE) {
            lines.push(format!(
                "{} (priority {}, {})",
                region.id,
                region.priority,
                region.region_type()
            ));
        }
        Ok(Reply::lines(lines))
    }
}

impl Command for Teleport {
    fn spec(&self) -> &'static CommandSpec {
        &TELEPORT_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        if !host.actor_is_player() {
            return Err(Error::Usage(
                "This command must be run by a player.".to_owned(),
            ));
        }
        let id = RegionId::new(args.require(0, "a region id")?)?;
        let region = host
            .region(id.as_str())
            .cloned()
            .ok_or_else(|| Error::UnknownRegion(id.clone()))?;
        if !host.may("teleport", Some(&region)) {
            return Err(Error::PermissionDenied {
                node: TELEPORT_SPEC.permission.to_owned(),
            });
        }

        let target = if args.has('s') {
            match effective_flag(host, &region, "spawn") {
                Some(FlagValue::Location(location)) => location.block_pos(),
                _ => {
                    return Err(Error::Usage(
                        "The region has no spawn point associated.".to_owned(),
                    ));
                }
            }
        } else if args.has('c') {
            crate::region::anchor(&region)
                .ok_or_else(|| Error::Usage("The region has no center point.".to_owned()))?
        } else {
            match effective_flag(host, &region, "teleport") {
                Some(FlagValue::Location(location)) => location.block_pos(),
                _ => {
                    return Err(Error::Usage(
                        "The region has no teleport point associated.".to_owned(),
                    ));
                }
            }
        };

        host.teleport(target);
        let message = teleport_message(host, &region);
        Ok(Reply::line(message.replace("%id%", region.id.as_str())))
    }
}

static SELECT_COMMAND: Select = Select;
static INFO_COMMAND: Info = Info;
static LIST_COMMAND: List = List;
static TELEPORT_COMMAND: Teleport = Teleport;
static COMMANDS: [&'static dyn Command; 4] = [
    &SELECT_COMMAND,
    &INFO_COMMAND,
    &LIST_COMMAND,
    &TELEPORT_COMMAND,
];

/// Every command this lane owns.
pub fn commands() -> &'static [&'static dyn Command] {
    &COMMANDS
}

fn standing_region(host: &mut dyn CommandHost, allow_global: bool) -> Result<Region> {
    if !host.actor_is_player() {
        return Err(Error::Usage(
            "Please specify the region with /region info -w world_name region_name.".to_owned(),
        ));
    }
    let position = host.actor_position().ok_or_else(|| {
        Error::Usage("You're not standing in a region. Specify an ID instead.".to_owned())
    })?;
    let regions = host.query_at(position).regions().to_vec();
    match regions.len() {
        0 if allow_global => match host.region(GLOBAL_REGION_ID) {
            Some(global) => Ok(global.clone()),
            None => {
                let global = Region::global();
                host.add_region(global.clone())?;
                Ok(global)
            }
        },
        0 => Err(Error::Usage(
            "You're not standing in a region. Specify an ID if you want to select a specific region."
                .to_owned(),
        )),
        1 => Ok(regions[0].clone()),
        _ => {
            let ids: Vec<&str> = regions.iter().map(|region| region.id.as_str()).collect();
            Err(Error::Usage(format!(
                "You're standing in several regions (please pick one): {}",
                ids.join(", ")
            )))
        }
    }
}

fn effective_flag(host: &dyn CommandHost, region: &Region, name: &str) -> Option<FlagValue> {
    let mut current = Some(region.clone());
    let mut steps = 0;
    while let Some(region) = current {
        if let Some(value) = region.flags.get(name) {
            return Some(value.clone());
        }
        steps += 1;
        if steps > 256 {
            break;
        }
        current = region
            .parent
            .as_ref()
            .and_then(|parent| host.region(parent.as_str()).cloned());
    }
    None
}

fn teleport_message(host: &dyn CommandHost, region: &Region) -> String {
    if let Some(FlagValue::Text(message)) = effective_flag(host, region, "teleport-message") {
        return message;
    }
    crate::flag::get("teleport-message")
        .and_then(|spec| spec.default.as_ref())
        .and_then(|value| match value {
            FlagValue::Text(text) => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_else(|| "Welcome to %id%".to_owned())
}

fn selection_help() -> &'static str {
    "Please select an area first. Use WorldEdit to make a selection! (see: https://worldedit.enginehub.org/en/latest/usage/regions/selections/)."
}
