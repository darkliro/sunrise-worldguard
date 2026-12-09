//! `setpriority` and `setparent`.
//!
//! Owner: lane **W3-D**. Registered in `command/mod.rs` by the crate
//! author; this file is the only place its behaviour lives.

use crate::command::{Args, Command, CommandHost, CommandSpec, Reply};
use crate::error::{Error, Result};
use crate::ids::RegionId;

static PRIORITY_SPEC: CommandSpec = CommandSpec {
    root: "setpriority",
    aliases: &["setpriority", "priority", "pri"],
    usage: "<id> <priority>",
    letter_flags: "w:",
    permission: "worldguard.region.setpriority.<own|member>.<id>",
    min_args: 2,
    max_args: Some(2),
    description: "Set the priority of a region",
};

static PARENT_SPEC: CommandSpec = CommandSpec {
    root: "setparent",
    aliases: &["setparent", "parent", "par"],
    usage: "<id> [parent-id]",
    letter_flags: "w:",
    permission: "worldguard.region.setparent.<own|member>.<id>",
    min_args: 1,
    max_args: Some(2),
    description: "Set the parent of a region",
};

struct SetPriority;
struct SetParent;

impl Command for SetPriority {
    fn spec(&self) -> &'static CommandSpec {
        &PRIORITY_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        let id = RegionId::new(args.require(0, "a region id")?)?;
        let raw = args.require(1, "a priority")?;
        let priority = raw
            .parse::<i32>()
            .map_err(|_| Error::Usage(format!("'{raw}' is not a whole number")))?;
        let existing = host
            .region(id.as_str())
            .cloned()
            .ok_or_else(|| Error::UnknownRegion(id.clone()))?;
        if !host.may("setpriority", Some(&existing)) {
            return Err(Error::PermissionDenied {
                node: PRIORITY_SPEC.permission.to_owned(),
            });
        }
        host.set_priority(id.as_str(), priority)?;
        Ok(Reply::line(format!(
            "Priority of '{id}' set to {priority} (higher numbers override)."
        )))
    }
}

impl Command for SetParent {
    fn spec(&self) -> &'static CommandSpec {
        &PARENT_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        let id = RegionId::new(args.require(0, "a region id")?)?;
        let child = host
            .region(id.as_str())
            .cloned()
            .ok_or_else(|| Error::UnknownRegion(id.clone()))?;
        if !host.may("setparent", Some(&child)) {
            return Err(Error::PermissionDenied {
                node: PARENT_SPEC.permission.to_owned(),
            });
        }

        let parent = match args.get(1) {
            Some(raw) => {
                let parent_id = RegionId::new(raw)?;
                let parent = host
                    .region(parent_id.as_str())
                    .cloned()
                    .ok_or_else(|| Error::UnknownRegion(parent_id.clone()))?;
                if !host.may("setparent", Some(&parent)) {
                    return Err(Error::PermissionDenied {
                        node: PARENT_SPEC.permission.to_owned(),
                    });
                }
                Some(parent)
            }
            None => None,
        };

        if let Err(Error::CircularInheritance { child, parent }) = host.set_parent(
            id.as_str(),
            parent.as_ref().map(|region| region.id.as_str()),
        ) {
            return Err(Error::Usage(format!(
                "Uh oh! Setting '{parent}' to be the parent of '{child}' would cause circular inheritance."
            )));
        }
        let mut lines = vec![format!("Inheritance set for region '{id}'.")];
        match parent {
            Some(parent) => lines.push(format!("(Current inheritance: {} < {})", id, parent.id)),
            None => lines.push("Region is now orphaned.".to_owned()),
        }
        Ok(Reply::lines(lines))
    }
}

static PRIORITY_COMMAND: SetPriority = SetPriority;
static PARENT_COMMAND: SetParent = SetParent;
static COMMANDS: [&'static dyn Command; 2] = [&PRIORITY_COMMAND, &PARENT_COMMAND];

/// Every command this lane owns here.
pub fn commands() -> &'static [&'static dyn Command] {
    &COMMANDS
}
