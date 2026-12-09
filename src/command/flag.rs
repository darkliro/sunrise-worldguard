//! `flag`: the `<id> <flag> [-w] [-g group] [-e] [-h page] [value…]` grammar,
//! including the joined value, the clear-both behaviour and the two warnings.
//!
//! Owner: lane **W3-C**. Registered in `command/mod.rs` by the crate
//! author; this file is the only place its behaviour lives.

use crate::command::{Args, Command, CommandHost, CommandSpec, Reply};
use crate::error::{Error, Result};
use crate::flag::{RegionGroup, fuzzy_match};
use crate::ids::RegionId;
use crate::region::Region;

static FLAG_SPEC: CommandSpec = CommandSpec {
    root: "flag",
    aliases: &["flag", "f"],
    usage: "<id> <flag> [-w world] [-g group] [value]",
    letter_flags: "g:w:eh:",
    permission: "worldguard.region.flag.regions + worldguard.region.flag.flags.<flag>",
    min_args: 2,
    max_args: None,
    description: "Set flags",
};

/// How many flag names one `-h` page holds.
const HELPER_PAGE_SIZE: usize = 18;

struct Flag;

impl Command for Flag {
    fn spec(&self) -> &'static CommandSpec {
        &FLAG_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        let id = RegionId::new(args.require(0, "a region id")?)?;
        let requested = args.require(1, "a flag name")?;
        let existing = existing_region(host, &id)?;
        if !host.may("flag", Some(&existing)) {
            return Err(Error::PermissionDenied {
                node: "worldguard.region.flag.regions".to_owned(),
            });
        }

        let spec =
            fuzzy_match(requested).ok_or_else(|| Error::UnknownFlag(requested.to_owned()))?;
        let available = host
            .flags()
            .iter()
            .find(|(name, _)| *name == spec.name)
            .map(|(_, takes_group)| *takes_group)
            .ok_or_else(|| Error::UnknownFlag(requested.to_owned()))?;

        let mut value = args.joined_from(2);
        if args.has('e') {
            if value.is_some() {
                return Err(Error::Usage(
                    "You cannot use -e(mpty) with a flag value.".to_owned(),
                ));
            }
            value = Some(String::new());
        }
        if !host.may_set_flag(&existing, spec.name, value.as_deref()) {
            return Err(Error::PermissionDenied {
                node: format!("worldguard.region.flag.flags.{}", spec.name),
            });
        }

        let group = match args.value('g') {
            Some(raw) => {
                if !available {
                    return Err(Error::NoRegionGroup(spec.name.to_owned()));
                }
                Some(RegionGroup::parse(raw).ok_or_else(|| {
                    Error::Usage(format!(
                        "Unknown region group '{raw}'; expected members, owners, non-members, non-owners, all or none."
                    ))
                })?)
            }
            None => None,
        };

        let mut lines = Vec::new();
        if value.is_some() {
            match spec.name {
                "build" | "block-break" | "block-place" => lines.push(format!(
                    "WARNING: Setting '{}' is not required for protection and completely overrides default protection.",
                    spec.name
                )),
                "passthrough" => lines.push(
                    "WARNING: This flag is unrelated to moving through regions, and it overrides build checks."
                        .to_owned(),
                ),
                _ => {}
            }
        }

        match value {
            Some(raw) => {
                let rendered = host.set_flag(
                    id.as_str(),
                    spec.name,
                    Some(raw.as_str()),
                    group.map(RegionGroup::as_str),
                )?;
                lines.push(format!(
                    "Region flag {} set on '{}' to '{}'.",
                    spec.name, id, rendered
                ));
            }
            None if group.is_none() => {
                host.set_flag(id.as_str(), spec.name, None, None)?;
                lines.push(format!(
                    "Region flag {} removed from '{}'. (Any -g(roups) were also removed.)",
                    spec.name, id
                ));
            }
            None => {}
        }

        if let Some(group) = group {
            if group != spec.group_default {
                host.set_flag(id.as_str(), spec.name, None, Some(group.as_str()))?;
                lines.push(format!("Region group flag for '{}' set.", spec.name));
            } else {
                host.set_flag(id.as_str(), spec.name, None, Some(group.as_str()))?;
                lines.push(format!(
                    "Region group flag for '{}' reset to default.",
                    spec.name
                ));
            }
        }

        if args.has('h') {
            let page = args.value_as::<usize>('h')?.unwrap_or(1).max(1);
            lines.extend(flag_helper(host, page));
        } else {
            let flags = host
                .region(id.as_str())
                .map(current_flags)
                .unwrap_or_else(|| "(none)".to_owned());
            lines.push(format!("(Current flags: {flags})"));
        }
        Ok(Reply::lines(lines))
    }
}

static FLAG_COMMAND: Flag = Flag;
static COMMANDS: [&'static dyn Command; 1] = [&FLAG_COMMAND];

/// Every command this lane owns.
pub fn commands() -> &'static [&'static dyn Command] {
    &COMMANDS
}

fn existing_region(host: &mut dyn CommandHost, id: &RegionId) -> Result<Region> {
    if let Some(region) = host.region(id.as_str()) {
        return Ok(region.clone());
    }
    if id.is_global() {
        let global = Region::global();
        host.add_region(global.clone())?;
        return Ok(global);
    }
    Err(Error::UnknownRegion(id.clone()))
}

fn current_flags(region: &Region) -> String {
    if region.flags.is_empty() {
        "(none)".to_owned()
    } else {
        region
            .flags
            .iter()
            .map(|(name, value)| format!("{name}={}", crate::flag::marshal(value)))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn flag_helper(host: &dyn CommandHost, page: usize) -> Vec<String> {
    let mut names: Vec<&str> = host.flags().iter().map(|(name, _)| *name).collect();
    names.sort_unstable();
    let pages = names.len().div_ceil(HELPER_PAGE_SIZE).max(1);
    if page > pages {
        return vec![format!(
            "No flags on page {page}; there are {pages} page(s)."
        )];
    }
    let start = (page - 1) * HELPER_PAGE_SIZE;
    vec![format!(
        "Available flags (page {page}/{pages}): {}",
        names[start..(start + HELPER_PAGE_SIZE).min(names.len())].join(", ")
    )]
}
