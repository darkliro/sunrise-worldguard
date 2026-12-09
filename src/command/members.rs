//! `addmember`, `addowner`, `removemember`, `removeowner` and `toggle-bypass`.
//!
//! Owner: lane **W3-D**. Registered in `command/mod.rs` by the crate
//! author; this file is the only place its behaviour lives.

use crate::command::{Args, Command, CommandHost, CommandSpec, Reply};
use crate::error::{Error, Result};
use crate::ids::RegionId;
use crate::region::Region;

static ADD_MEMBER_SPEC: CommandSpec = CommandSpec {
    root: "addmember",
    aliases: &["addmember", "addmember", "addmem", "am"],
    usage: "<id> <members...>",
    letter_flags: "nw:",
    permission: "worldguard.region.addmember.<own|member>.<id>",
    min_args: 2,
    max_args: None,
    description: "Add a member to a region",
};

static ADD_OWNER_SPEC: CommandSpec = CommandSpec {
    root: "addowner",
    aliases: &["addowner", "addowner", "ao"],
    usage: "<id> <owners...>",
    letter_flags: "nw:",
    permission: "worldguard.region.addowner.<unclaimed|own|member>.<id>",
    min_args: 2,
    max_args: None,
    description: "Add an owner to a region",
};

static REMOVE_MEMBER_SPEC: CommandSpec = CommandSpec {
    root: "removemember",
    aliases: &["removemember", "remmember", "removemem", "remmem", "rm"],
    usage: "<id> <members...>",
    letter_flags: "naw:",
    permission: "worldguard.region.removemember.<own|member>.<id>",
    min_args: 1,
    max_args: None,
    description: "Remove a member from a region",
};

static REMOVE_OWNER_SPEC: CommandSpec = CommandSpec {
    root: "removeowner",
    aliases: &["removeowner", "remowner", "ro"],
    usage: "<id> <owners...>",
    letter_flags: "naw:",
    permission: "worldguard.region.removeowner.<own|member>.<id>",
    min_args: 1,
    max_args: None,
    description: "Remove an owner from a region",
};

static BYPASS_SPEC: CommandSpec = CommandSpec {
    root: "toggle-bypass",
    aliases: &["toggle-bypass", "bypass"],
    usage: "[on|off]",
    letter_flags: "",
    permission: "worldguard.region.toggle-bypass",
    min_args: 0,
    max_args: Some(1),
    description: "Toggle region bypassing, effectively ignoring bypass permissions.",
};

struct AddMember;
struct AddOwner;
struct RemoveMember;
struct RemoveOwner;
struct ToggleBypass;

impl Command for AddMember {
    fn spec(&self) -> &'static CommandSpec {
        &ADD_MEMBER_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        add_domains(args, host, false, ADD_MEMBER_SPEC.permission)
    }
}

impl Command for AddOwner {
    fn spec(&self) -> &'static CommandSpec {
        &ADD_OWNER_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        add_domains(args, host, true, ADD_OWNER_SPEC.permission)
    }
}

impl Command for RemoveMember {
    fn spec(&self) -> &'static CommandSpec {
        &REMOVE_MEMBER_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        remove_domains(
            args,
            host,
            false,
            "removemember",
            REMOVE_MEMBER_SPEC.permission,
        )
    }
}

impl Command for RemoveOwner {
    fn spec(&self) -> &'static CommandSpec {
        &REMOVE_OWNER_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        remove_domains(
            args,
            host,
            true,
            "removeowner",
            REMOVE_OWNER_SPEC.permission,
        )
    }
}

impl Command for ToggleBypass {
    fn spec(&self) -> &'static CommandSpec {
        &BYPASS_SPEC
    }

    fn run(&self, args: &Args, host: &mut dyn CommandHost) -> Result<Reply> {
        if !host.actor_is_player() {
            return Err(Error::Usage(
                "This command must be run by a player.".to_owned(),
            ));
        }
        if !host.may("toggle-bypass", None) {
            return Err(Error::PermissionDenied {
                node: BYPASS_SPEC.permission.to_owned(),
            });
        }
        let enable = match args.get(0) {
            Some(raw) if raw.eq_ignore_ascii_case("on") => true,
            Some(raw) if raw.eq_ignore_ascii_case("off") => false,
            Some(_) => {
                return Err(Error::Usage(
                    "Allowed optional arguments are: on, off".to_owned(),
                ));
            }
            None => !host.bypass(),
        };
        let actual = host.toggle_bypass()?;
        if actual != enable {
            // Toggling is the only mutation the seam exposes; a second toggle
            // restores the requested state.
            host.toggle_bypass()?;
        }
        if enable {
            Ok(Reply::line(
                "You are now bypassing region protection (as long as you have permission).",
            ))
        } else {
            Ok(Reply::line(
                "You are no longer bypassing region protection.",
            ))
        }
    }
}

static ADD_MEMBER_COMMAND: AddMember = AddMember;
static ADD_OWNER_COMMAND: AddOwner = AddOwner;
static REMOVE_MEMBER_COMMAND: RemoveMember = RemoveMember;
static REMOVE_OWNER_COMMAND: RemoveOwner = RemoveOwner;
static BYPASS_COMMAND: ToggleBypass = ToggleBypass;
static COMMANDS: [&'static dyn Command; 5] = [
    &ADD_MEMBER_COMMAND,
    &ADD_OWNER_COMMAND,
    &REMOVE_MEMBER_COMMAND,
    &REMOVE_OWNER_COMMAND,
    &BYPASS_COMMAND,
];

/// Every command this lane owns here.
pub fn commands() -> &'static [&'static dyn Command] {
    &COMMANDS
}

fn add_domains(
    args: &Args,
    host: &mut dyn CommandHost,
    owners: bool,
    permission: &'static str,
) -> Result<Reply> {
    let id = RegionId::new(args.require(0, "a region id")?)?;
    let region = region_or_global(host, &id)?;
    let action = if owners { "addowner" } else { "addmember" };
    if !host.may(action, Some(&region)) {
        return Err(Error::PermissionDenied {
            node: permission.to_owned(),
        });
    }
    let names: Vec<String> = args.positional().iter().skip(1).cloned().collect();
    if names.is_empty() {
        return Err(Error::Usage("List some names to add.".to_owned()));
    }
    host.add_domains(id.as_str(), owners, &names)?;
    Ok(Reply::line(format!(
        "Region '{id}' updated with new {}.",
        if owners { "owners" } else { "members" }
    )))
}

fn remove_domains(
    args: &Args,
    host: &mut dyn CommandHost,
    owners: bool,
    action: &str,
    permission: &'static str,
) -> Result<Reply> {
    let id = RegionId::new(args.require(0, "a region id")?)?;
    let region = region_or_global(host, &id)?;
    if !host.may(action, Some(&region)) {
        return Err(Error::PermissionDenied {
            node: permission.to_owned(),
        });
    }

    let names: Vec<String> = if args.has('a') {
        let domains = if owners {
            &region.owners
        } else {
            &region.members
        };
        domains.players.iter().cloned().collect()
    } else {
        let names: Vec<String> = args.positional().iter().skip(1).cloned().collect();
        if names.is_empty() {
            return Err(Error::Usage(
                "List some names to remove, or use -a to remove all.".to_owned(),
            ));
        }
        names
    };

    host.remove_domains(id.as_str(), owners, &names)?;
    Ok(Reply::line(format!(
        "Region '{id}' updated with {} removed.",
        if owners { "owners" } else { "members" }
    )))
}

fn region_or_global(host: &mut dyn CommandHost, id: &RegionId) -> Result<Region> {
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
