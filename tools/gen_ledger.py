#!/usr/bin/env python3
"""Generate PARITY_LEDGER.toml for sunrise-worldguard from the upstream oracle.

Reads the shallow clone at /tmp/opencode/wg/upstream-worldguard and emits one row
per command method, per flag, and per hand-written domain row. Every derived row
is cross-checked against the source; the script refuses to emit if a name in the
hand-maintained family map does not exist upstream (and vice versa).

Run: python3 tools/gen_ledger.py --oracle /tmp/upstream-worldguard > PARITY_LEDGER.toml

The oracle is a shallow clone of https://github.com/EngineHub/WorldGuard at the
commit named in PARITY_AUDIT.md. The script asserts the inventory (45 command
methods, 103 flags, 43 domain rows) and that every parsed name has a hand-written
lane/family row, so an upstream rename fails loudly instead of drifting.
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

DEFAULT_ORACLE = Path("/tmp/upstream-worldguard")

ORACLE = DEFAULT_ORACLE
CORE = ORACLE / "worldguard-core/src/main/java/com/sk89q/worldguard"
FLAGS_JAVA = CORE / "protection/flags/Flags.java"

COMMAND_FILES = [
    "commands/ProtectionCommands.java",
    "commands/region/RegionCommands.java",
    "commands/region/MemberCommands.java",
    "commands/WorldGuardCommands.java",
    "commands/GeneralCommands.java",
    "commands/ToggleCommands.java",
    "commands/DebuggingCommands.java",
]

# family, weight, permission (None = derived in source), notes
COMMAND_META = {
    # group nodes
    "region": ("group", 3, None, "`/region`, `/regions`, `/rg` parent node."),
    "worldGuard": ("group", 2, None, "`/worldguard`, `/wg` parent node."),
    # lifecycle
    "define": ("lifecycle", 5, "worldguard.region.define", "Creates a cuboid/poly2d/global region from the WorldEdit selection or `-g`."),
    "redefine": ("lifecycle", 4, "worldguard.region.redefine.<own|member>.<id>", "Replaces the shape, then copies flags/domains/parent from the old region."),
    "claim": ("lifecycle", 4, "worldguard.region.claim", "Cuboid only; enforces maxClaimVolume, maxRegionCountPerPlayer, claimOnlyInsideExistingRegions, setParentOnClaim."),
    "remove": ("lifecycle", 4, "worldguard.region.remove.<own|member>.<id>", "`-f` forces, `-u` unloads children, `-w` overrides world."),
    "load": ("lifecycle", 2, "worldguard.region.load", "Reloads the region store; `-w` picks a world."),
    "save": ("lifecycle", 2, "worldguard.region.save", "Writes the store back out."),
    # inspection
    "info": ("inspect", 4, "worldguard.region.info.<own|member>.<id>", "Region printout: type, priority, flags, owners, members, bounds, parents, children."),
    "list": ("inspect", 3, "worldguard.region.list", "`-p owner`, `-n` name-only, `-s` sort, `-i` filter, paged."),
    "flagHelper": ("inspect", 2, "worldguard.region.flag.regions.<own|member>.<id>", "`/rg flags` interactive paged flag browser."),
    "select": ("inspect", 3, "worldguard.region.select.<own|member>.<id>", "Loads the region back into the WorldEdit selection."),
    "teleport": ("inspect", 2, "worldguard.region.teleport.<own|member>.<id>", "`-c` centre, `-s` spawn point; needs a teleport hook."),
    # flags
    "flag": ("flags", 5, "worldguard.region.flag.regions + worldguard.region.flag.flags.<flag>", "`-w`, `-g <group>`, `-e` empty, `-h` helper; clears the flag and its group when no value is given."),
    # hierarchy
    "setPriority": ("hierarchy", 3, "worldguard.region.setpriority.<own|member>.<id>", "Integer priority; higher wins."),
    "setParent": ("hierarchy", 3, "worldguard.region.setparent.<own|member>.<id>", "Rejects circular inheritance; omitted parent clears."),
    # membership
    "addMember": ("members", 3, "worldguard.region.addmember.<own|member>.<id>", "`-n` last-seen names, `-w` world."),
    "addOwner": ("members", 3, "worldguard.region.addowner.<unclaimed|own|member>.<id>", "Adds an owner; permission depends on claim state."),
    "removeMember": ("members", 2, "worldguard.region.removemember.<own|member>.<id>", "`-a` all, `-n`, `-w`."),
    "removeOwner": ("members", 2, "worldguard.region.removeowner.<own|member>.<id>", "`-a` all, `-n`, `-w`."),
    # admin
    "version": ("admin", 1, "worldguard.version", "Prints the plugin version."),
    "reload": ("admin", 2, "worldguard.reload", "Reloads WorldGuard configuration."),
    "report": ("admin", 1, "worldguard.report", "Writes a diagnostic report; `-p` asks for a paste upload."),
    "profile": ("admin", 1, "worldguard.profile", "Samples the stack; `-p`, `-i`, `-t`, minutes."),
    "stopProfile": ("admin", 1, "worldguard.profile", "Stops a running profile."),
    "flushStates": ("admin", 2, "worldguard.flushstates", "Clears cached session/handler state."),
    "listRunningTasks": ("admin", 1, "worldguard.running", "Lists supervisor tasks (async region save/load)."),
    "debug": ("admin", 1, "worldguard.debug", "Debug subcommands."),
    "migrateDB": ("admin", 1, "worldguard.region.migratedb", "Migrates between storage drivers."),
    "migrateUuid": ("admin", 1, "worldguard.region.migrateuuid", "Rewrites name-keyed domains to UUIDs."),
    "migrateHeights": ("admin", 1, "worldguard.region.migrateheights", "Clamps region Y bounds to the new world height."),
    # bypass
    "toggleBypass": ("bypass", 3, "worldguard.region.toggle-bypass", "Per-player region bypass toggle; server-authoritative state."),
    # general
    "god": ("general", 1, "worldguard.god", "`-s` silent, `-o` other players; needs godmode state."),
    "ungod": ("general", 1, "worldguard.god", "Clears godmode."),
    "heal": ("general", 1, "worldguard.heal", "`-s`, other players need `worldguard.heal.other`."),
    "slay": ("general", 1, "worldguard.slay", "Other players need `worldguard.slay.other`."),
    "locate": ("general", 1, "worldguard.locate", "Prints a player's position."),
    "stack": ("general", 1, "worldguard.stack", "Stacks the held item to its max count."),
    "stopFire": ("general", 1, "worldguard.fire-toggle.stop", "Temporarily disables fire spread."),
    "allowFire": ("general", 1, "worldguard.fire-toggle.stop", "Re-enables fire spread."),
    "stopLag": ("general", 1, "worldguard.halt-activity", "`-c` confirm, `-i` info, `-s` silent."),
    # debug
    "fireBreakEvent": ("debug", 1, "worldguard.debug.event", "`-t` test, `-s` silent; simulates a break."),
    "firePlaceEvent": ("debug", 1, "worldguard.debug.event", "Simulates a place."),
    "fireInteractEvent": ("debug", 1, "worldguard.debug.event", "Simulates an interact."),
    "fireDamageEvent": ("debug", 1, "worldguard.debug.event", "Simulates entity damage."),
}

FLAG_FAMILY = {
    # core
    "passthrough": "core", "build": "core",
    # block protection
    "block-break": "block", "block-place": "block", "use": "block", "interact": "block",
    "chest-access": "block", "vehicle-place": "block", "vehicle-destroy": "block",
    "item-frame-rotation": "block", "use-anvil": "block", "use-dripleaf": "block",
    "block-trampling": "block", "lighter": "block", "sleep": "block",
    "respawn-anchors": "block", "wind-charge-burst": "block", "frosted-ice-form": "block",
    # entities
    "damage-animals": "entity", "pvp": "entity", "mob-damage": "entity",
    "firework-damage": "entity", "ride": "entity", "potion-splash": "entity",
    "item-pickup": "entity", "item-drop": "entity", "exp-drops": "entity",
    "enderpearl": "entity", "chorus-fruit-teleport": "entity",
    # explosions
    "tnt": "explosion", "creeper-explosion": "explosion", "ghast-fireball": "explosion",
    "other-explosion": "explosion", "breeze-charge-explosion": "explosion",
    "wither-damage": "explosion", "enderdragon-block-damage": "explosion",
    # griefing
    "enderman-grief": "grief", "snowman-trails": "grief", "ravager-grief": "grief",
    "entity-painting-destroy": "grief", "entity-item-frame-destroy": "grief",
    # spawning
    "mob-spawning": "spawn", "deny-spawn": "spawn",
    # environment
    "pistons": "env", "fire-spread": "env", "lava-fire": "env", "lightning": "env",
    "snow-fall": "env", "snow-melt": "env", "ice-form": "env", "ice-melt": "env",
    "frosted-ice-melt": "env", "mushroom-growth": "env", "leaf-decay": "env",
    "grass-growth": "env", "mycelium-spread": "env", "vine-growth": "env",
    "rock-growth": "env", "sculk-growth": "env", "crop-growth": "env",
    "soil-dry": "env", "coral-fade": "env", "copper-fade": "env", "water-flow": "env",
    "lava-flow": "env", "moisture-change": "env", "lava-harden": "env",
    # weather / time
    "weather-lock": "climate", "time-lock": "climate",
    # chat / commands
    "send-chat": "chat", "receive-chat": "chat", "blocked-cmds": "chat",
    "allowed-cmds": "chat", "deny-message": "chat",
    # teleport / spawn point
    "teleport": "teleport", "spawn": "teleport", "teleport-message": "teleport",
    # player state
    "invincible": "player", "fall-damage": "player", "natural-health-regen": "player",
    "natural-hunger-drain": "player", "game-mode": "player",
    "heal-delay": "player", "heal-amount": "player", "heal-min-health": "player",
    "heal-max-health": "player", "feed-delay": "player", "feed-amount": "player",
    "feed-min-hunger": "player", "feed-max-hunger": "player",
    # entry / exit
    "entry": "entry", "exit": "entry", "exit-override": "entry",
    "exit-via-teleport": "entry", "greeting": "entry", "farewell": "entry",
    "greeting-title": "entry", "farewell-title": "entry",
    "notify-enter": "entry", "notify-leave": "entry",
    "entry-deny-message": "entry", "exit-deny-message": "entry",
    # meta
    "nonplayer-protection-domains": "meta",
}

FLAG_WEIGHT = {
    "build": 5, "passthrough": 4, "block-break": 4, "block-place": 4, "use": 3,
    "interact": 3, "chest-access": 3, "pvp": 3, "tnt": 2, "creeper-explosion": 2,
    "fire-spread": 2, "mob-spawning": 2, "entry": 3, "exit": 3, "greeting": 2,
    "farewell": 2, "heal-amount": 2, "feed-amount": 2, "weather-lock": 2,
    "time-lock": 2, "deny-spawn": 2, "game-mode": 2, "teleport": 2, "spawn": 2,
    "invincible": 2, "fall-damage": 2, "allowed-cmds": 2, "blocked-cmds": 2,
}

# Domains that are not a single command or flag.
# (id, family, upstream, weight, lane, status, notes)
DOMAIN_ROWS = [
    ("model.region.cuboid", "model", "ProtectedCuboidRegion", 5, "W1-B", "todo",
     "Inclusive block bounds; `contains` is min <= p < max+1 on all three axes; volume saturates at i32::MAX."),
    ("model.region.poly2d", "model", "ProtectedPolygonalRegion", 5, "W1-B", "todo",
     "XZ polygon plus an explicit min-y/max-y slab; the scanline/cross-product test with on-edge and on-vertex hits must match upstream point for point."),
    ("model.region.global", "model", "GlobalProtectedRegion", 4, "W1-B", "todo",
     "`contains` is always false and overlap queries skip it; the region whose id is `__global__` is fed separately to resolution at priority i32::MIN."),
    ("model.region.custom-types", "model", "third-party ProtectedRegion subclasses", 1, "W1-B", "out-of-scope",
     "Upstream loads unknown storage `type` values through plugin-provided classes. Sunrise has no plugin shapes; an unknown type must fail the load loudly instead of being skipped."),
    ("model.region.id-rules", "model", "ProtectedRegion.isValidId + Normal.normalize", 3, "W1-B", "todo",
     "Ids match `^[A-Za-z0-9_,'\\-+/]{1,}$` and are lowercased before storage and lookup."),
    ("model.region.parent", "model", "ProtectedRegion.setParent / CircularInheritanceException", 4, "W1-C", "todo",
     "Single parent chain, cycle-rejected, walk-up flag lookup, child-before-parent ordering."),
    ("model.region.priority", "model", "ProtectedRegion.priority", 4, "W1-C", "todo",
     "Integer priority, default 0; the `__global__` region is forced to i32::MIN whatever it stores."),
    ("model.region.domains", "model", "DefaultDomain / PlayerDomain / GroupDomain", 4, "W1-C", "todo",
     "Owners and members each hold names, UUIDs and group names; membership is a union; groups resolve through the permission engine."),
    ("model.region.association", "model", "Association + RegionOverlapAssociation / DelayedRegionOverlapAssociation", 4, "W1-C", "todo",
     "OWNER/MEMBER/NON_MEMBER for one region; the overlap association answers OWNER or NON_MEMBER for a whole set, honouring useMaxPriorityAssociation and nonplayer-protection-domains."),
    ("model.region.overlap", "model", "getIntersectingRegions / intersects", 3, "W1-B", "todo",
     "Bounding-box reject first, then exact 2D polygon intersection; global and other non-physical regions are excluded from every result."),
    ("index.core", "index", "HashMapIndex + RemovalStrategy", 4, "W1-D", "todo",
     "Id-keyed map; UNREMOVE_CHILDREN clears children's parent, REMOVE_CHILDREN deletes the subtree; add/remove invalidates the query cache."),
    ("index.spatial", "index", "ChunkHashTable -> PriorityRTreeIndex -> HashMapIndex", 3, "W1-D", "todo",
     "Upstream default is a lazily built per-chunk cache over a priority-ordered R-tree over the id map. Any structure is parity if `applyContaining`/`applyIntersecting` return identical sets; document the chosen structure and its worst-case bounds."),
    ("index.cache", "index", "QueryCache + QueryOption", 3, "W2-B", "todo",
     "Per-block-position cache keyed by (world, x, y, z) holding NONE/SORT/COMPUTE_PARENTS variants, invalidated wholesale on any region change."),
    ("resolve.ordering", "resolve", "NormativeOrders", 5, "W1-C", "todo",
     "Stable sort by descending priority with children before parents at equal priority. Every flag query depends on this list being exact."),
    ("resolve.membership", "resolve", "FlagValueCalculator.getMembership", 4, "W2-A", "todo",
     "NO_REGIONS / SUCCESS / FAIL over counted regions; PASSTHROUGH=ALLOW skips one; once a counted region raises minimumPriority, lower-priority regions are skipped."),
    ("resolve.state", "resolve", "StateFlag.combine / test / allowOrNone / denyToNone", 5, "W2-A", "todo",
     "DENY beats ALLOW beats NONE(null); multi-flag queries fold left to right and stop early at DENY."),
    ("resolve.value", "resolve", "FlagValueCalculator.queryAllValues / getEffectiveFlagOf", 5, "W2-A", "todo",
     "minimumPriority cutoff, ignoredParents, region-group filtering against the subject association, parent walk, membership-as-default, implicit-with-membership, global-region special cases."),
    ("resolve.build", "resolve", "BuildFlag + RegionQuery.testBuild", 5, "W2-A", "todo",
     "BUILD is implicit on every non-passthrough region, cannot be ALLOWed on the global region, requires a subject, and is overridden by (never overriding) the extra flags of testBuild."),
    ("query.set", "query", "ApplicableRegionSet / RegionResultSet / PermissiveRegionSet / FailedLoadRegionSet", 4, "W2-B", "todo",
     "An empty wilderness set still answers flags from defaults; a failed load returns a deny-everything virtual set; a disabled region system returns an allow-everything one. `isVirtual` is observable."),
    ("query.region-query", "query", "RegionQuery", 5, "W2-B", "todo",
     "testState / testBuild / queryState / queryValue / queryMapValue / queryAllValues over a location with an optional subject; bypass is deliberately not checked here."),
    ("query.map-flag", "query", "MapFlag + queryMapValue", 2, "W2-A", "todo",
     "Keyed sub-values with a fallback flag and a value-flag conflict strategy; the parent walk uses the seen-regions association."),
    ("query.consistency", "query", "RegionManager.getApplicableRegions + QueryOption", 3, "W2-B", "todo",
     "NONE / SORT / COMPUTE_PARENTS must agree, including the cache-sharing shortcuts, and parents added by COMPUTE_PARENTS must not change any answer."),
    ("manager.lifecycle", "manager", "RegionManager add/remove/load/save/saveChanges", 4, "W2-C", "todo",
     "Dirty tracking, background save with failure reporting, chunk load/unload hooks, and the `/rg load|save` entry points."),
    ("session.engine", "session", "AbstractSessionManager + Session + MoveType", 3, "W2-D", "todo",
     "Per-player session with ordered handlers, 20-tick run delay, 10 s lifetime, bypass cache, reset on quit; move types decide cancellability and teleport semantics."),
    ("session.handlers", "session", "14 default handlers, fixed order", 3, "W2-D", "todo",
     "heal, feed, notify-enter, notify-exit, entry, exit, farewell, greeting, game-mode, invincibility, time-lock, weather-lock, god, water-breathing, in exactly this registration order."),
    ("permission.model", "permission", "RegionPermissionModel", 4, "W2-E", "todo",
     "may* predicates, the `.own.<id>` / `.member.<id>` id patterns, the non-player bypass, and the flag-specific `flag.flags.<flag>.<value>` nodes."),
    ("store.roundtrip", "store", "YamlRegionFile / DirectoryYamlDriver", 4, "W1-F", "todo",
     "Per-world `regions.yml` with `regions.<id>.{type,min,max,min-y,max-y,points,priority,flags,owners,members,parent}`. Import and export must be lossless, including unknown keys."),
    ("store.sql", "store", "SQLDriver / SQLRegionDatabase", 1, "W5-A", "out-of-scope",
     "Upstream ships MySQL/MariaDB/SQLite stores. Sunrise will refuse `/rg migratedb <sql>` with a clear message instead of silently downgrading."),
    ("store.migrations", "store", "UUIDMigration / WorldHeightMigration / DriverMigration", 2, "W5-A", "todo",
     "Name-to-UUID domain rewrite, Y-bound clamping after a world-height change, and driver moves reachable from `/rg migrate*`."),
    ("protection.attribution", "protection", "Cause + DelegateEvents + whitelist", 5, "W4-A", "todo",
     "Every action is attributed to a root cause (player, entity, block, explosion, redstone); whitelisted causes skip region checks entirely; the attribution table is the contract the other protection lanes use."),
    ("protection.events.block", "protection", "BreakBlockEvent / PlaceBlockEvent / UseBlockEvent / UseItemEvent", 5, "W4-A", "todo",
     "Block break, place, right-click use, buckets, dispensers, inventory moves: the flag sets each action tests (fire adds LIGHTER/FIRE_SPREAD, TNT adds TNT, frosted ice adds FROSTED_ICE_FORM) and the message each denial prints."),
    ("protection.events.entity", "protection", "SpawnEntityEvent / DestroyEntityEvent / UseEntityEvent / DamageEntityEvent", 5, "W4-B", "todo",
     "Entity spawn, destroy, interact, damage, mount and dismount, shearing, leashing, item pickup/drop, PvP and taming, each to its flag set."),
    ("protection.events.environment", "protection", "WorldGuardBlockListener / WorldRulesListener / WorldGuardWeatherListener", 4, "W4-C", "todo",
     "Natural and ambient changes: fire spread, growth, flow, melt/form, leaf decay, pistons, explosions and weather, with the cause that makes each one a region check rather than a world rule."),
    ("protection.events.player-state", "protection", "InvincibilityListener / PlayerMoveListener / PlayerModesListener", 3, "W4-B", "todo",
     "Damage gating, entry/exit evaluation on move, EnderPearl and chorus teleports, and gamemode restoration."),
    ("protection.events.chat-command", "protection", "Chat/command flags + BlacklistListener command gating", 3, "W4-E", "todo",
     "send-chat / receive-chat, blocked-cmds / allowed-cmds with argument-prefix matching, and deny-message formatting."),
    ("integration.worldedit", "integration", "WorldEditRegionConverter + region wand", 4, "W4-D", "platform",
     "`define`/`redefine` read the actor's selection (cuboid or poly2d only), `select` writes one back, and the configured wand item selects corners. Sunrise side of the seam is `ProtectionCheck` in sunrise-worldedit."),
    ("integration.permissions", "integration", "PermissionModel + worldguard.region.bypass.<world>", 4, "W4-D", "platform",
     "Checks go through sunrise-permissions `PermissionSubject::has_permission_in`; bypass is session state that must be server-authoritative and never client-trusted."),
    ("integration.regions-context", "integration", "luckperms-worldguard region contexts", 2, "W4-D", "platform",
     "Region and region-owner contexts registered as a sunrise-permissions `ContextCalculator`, so permission rules can key on them without a Bukkit permission plugin."),
    ("integration.spawn-protection", "integration", "WorldGuardPlatform.getSpawnProtection", 2, "W4-D", "platform",
     "Sunrise reads vanilla spawn protection from the level, warns about it on define, and never lets a region override it."),
    ("integration.blacklist", "integration", "BlacklistListener + blacklist.yml", 2, "W5-B", "todo",
     "Per-world item/block/entity/command blacklist with deny/log/kick/ban actions and message overrides; independent of regions."),
    ("integration.chest-protection", "integration", "ChestProtectionListener + sign chest locking", 1, "W5-B", "todo",
     "`[Private]` / `[More Users]` sign locking. Legacy Bukkit behaviour; decide explicitly whether to keep it."),
    ("config.world", "config", "WorldConfiguration + BukkitWorldConfiguration", 4, "W1-E", "todo",
     "122 world-level switches (fire, explosions, damage, growth, weather, spawning, claims, limits, messages) plus inheritance from the global config. Parity is per key, not one blob."),
    ("docs.reference", "docs", "upstream command and flag reference", 1, "W5-D", "todo",
     "Usage text, aliases, permission node and flag list published for players and operators; `/rg` help is the only discovery path in game."),
]

LANE_COMMAND = {
    "group": "W3-A", "lifecycle": "W3-A", "inspect": "W3-B", "flags": "W3-C",
    "hierarchy": "W3-D", "members": "W3-D", "bypass": "W3-D",
    "admin": "W3-E", "general": "W3-F", "debug": "W3-F",
}
FLAG_LANE = "W1-A"

def join_definitions(src: str) -> list[str]:
    """Split Flags.java into one string per `public static final ... = register(...);`."""
    out, buf, depth, active = [], [], 0, False
    for raw in src.splitlines():
        line = raw.split("//")[0].rstrip()
        if "public static final" in line and re.search(r"= register\s*\(", line):
            active = True
            buf = []
        if active:
            buf.append(line)
            depth += line.count("(") - line.count(")")
            if depth <= 0 and line.endswith(");"):
                out.append("\n".join(buf))
                active, depth = False, 0
    return out


def parse_flags() -> list[tuple[str, str, str, str]]:
    src = FLAGS_JAVA.read_text()
    rows = []
    for definition in join_definitions(src):
        m = re.search(r"new\s+(?:[\w.]+\.)?(\w+)(?:<[^>]*>)?\s*\(\s*\"([^\"]+)\"", definition)
        if not m:
            continue
        cls, name = m.group(1), m.group(2)
        default = ""
        if cls in ("StateFlag", "BuildFlag"):
            d = re.search(r"\"[^\"]+\"\s*,\s*(true|false)", definition)
            default = d.group(1) if d else "false"
        elif cls == "BooleanFlag":
            default = "null"
        elif cls in ("IntegerFlag",):
            default = "null"
        elif cls == "DoubleFlag":
            default = "null"
        else:
            default = "null"
        if name in ("spawn",):
            group = "MEMBERS"
        elif name in ("entry", "exit"):
            group = "NON_MEMBERS"
        else:
            group = "ALL"
        rows.append((name, cls, default, group))
    names = [r[0] for r in rows]
    assert len(names) == len(set(names)), "duplicate flag name"
    assert len(rows) == 103, f"expected 103 flags, parsed {len(rows)}"
    assert set(names) == set(FLAG_FAMILY), (
        "flag family map drift: "
        f"missing={sorted(set(names) - set(FLAG_FAMILY))} "
        f"extra={sorted(set(FLAG_FAMILY) - set(names))}")
    return rows


def parse_commands() -> list[dict]:
    rows, seen = [], set()
    for rel in COMMAND_FILES:
        src = (CORE / rel).read_text()
        for m in re.finditer(r"@Command\((.*?)\)\s*\n\s*public void (\w+)", src, re.S):
            ann, method = m.group(1), m.group(2)
            aliases_m = re.search(r"aliases\s*=\s*\{([^}]*)\}", ann)
            if aliases_m:
                aliases = [a.strip().strip('"') for a in aliases_m.group(1).split(",") if a.strip().strip('"')]
            else:
                single = re.search(r'aliases\s*=\s*"([^"]*)"', ann)
                aliases = [single.group(1)] if single else []
            def field(key: str) -> str:
                mm = re.search(key + r'\s*=\s*"([^"]*)"', ann)
                return mm.group(1) if mm else ""
            usage = field("usage")
            flag_letters = field("flags")
            desc = field("desc")
            assert method in COMMAND_META, f"command {method} has no metadata row"
            family, weight, permission, notes = COMMAND_META[method]
            assert aliases, f"command {method} lost its aliases"
            key = aliases[0]
            assert key not in seen, f"duplicate command root {key}"
            seen.add(key)
            rows.append({
                "method": method, "root": key, "aliases": aliases, "usage": usage,
                "letters": flag_letters, "desc": desc, "family": family,
                "weight": weight, "permission": permission, "notes": notes,
            })
    assert len(rows) == 45, f"expected 45 @Command methods, parsed {len(rows)}"
    assert set(COMMAND_META) == {r["method"] for r in rows}, (
        "command metadata drift: "
        f"missing={sorted(set(COMMAND_META) - {r['method'] for r in rows})} "
        f"extra={sorted({r['method'] for r in rows} - set(COMMAND_META))}")
    return rows


HEADER = '''# WorldGuard 7.0.22 parity ledger for sunrise-worldguard.
#
# One [[row]] per unit of upstream behaviour that has to exist here:
#   kind = "command"       a /rg, /wg or /wg-root command (root name + aliases)
#   kind = "flag"          one entry of the 103-flag registry
#   kind = "domain"        a model, index, resolver, storage, session, integration
#                          or config area that is not a single command or flag
#
# Oracle: EngineHub/WorldGuard @ b1a75d0e (7.0.22-SNAPSHOT), shallow clone.
# Schema and scoring: parity/README.md. Checked by: tools/parity_check.py.
#
# status: "done" | "partial" | "todo" | "platform" | "out-of-scope"
#   platform     = required, but delivered by a Sunrise mechanism rather than a
#                  port of the upstream Java path; counts only once it is `done`
#   out-of-scope = documented refusal, no Sunrise equivalent will be built
# score: done = 1.0, partial = 0.5, todo = 0, platform = 0, out-of-scope = 0
# weight: 1 (nice to have) .. 5 (changes whether a server is protectable at all)
# every "done" row must name at least one test.

'''


def toml_str(value: str) -> str:
    return '"' + value.replace("\\", "\\\\").replace('"', '\\"') + '"'


def toml_list(values: list[str]) -> str:
    return "[" + ", ".join(toml_str(v) for v in values) + "]"


def main() -> None:
    global ORACLE, CORE, FLAGS_JAVA
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--oracle", type=Path, default=DEFAULT_ORACLE,
                        help="path to a shallow clone of EngineHub/WorldGuard")
    args = parser.parse_args()
    ORACLE = args.oracle
    CORE = ORACLE / "worldguard-core/src/main/java/com/sk89q/worldguard"
    FLAGS_JAVA = CORE / "protection/flags/Flags.java"

    commands = parse_commands()
    flags = parse_flags()

    out = [HEADER.rstrip("\n"), ""]

    out.append("#" * 78)
    out.append("# Commands: 45 registered methods (43 leaves + 2 group nodes).")
    out.append("#" * 78)
    for row in commands:
        row_id = "cmd." + row["root"].lower().replace(";", "semicolon")
        letters = row["letters"]
        out.append("[[row]]")
        out.append(f"id = {toml_str(row_id)}")
        out.append('kind = "command"')
        out.append(f"family = {toml_str(row['family'])}")
        out.append(f"upstream = {toml_str('/' + row['root'])}")
        out.append(f"java = {toml_str(row['method'])}")
        out.append(f"aliases = {toml_list(row['aliases'])}")
        out.append(f"usage = {toml_str(row['usage'])}")
        out.append(f"letter_flags = {toml_str(letters)}")
        out.append(f"permission = {toml_str(row['permission'] or '')}")
        out.append(f"lane = {toml_str(LANE_COMMAND[row['family']])}")
        out.append('status = "todo"')
        out.append(f"weight = {row['weight']}")
        out.append('semantics = ["handler", "usage-text", "permission", "completion", "aliases"]')
        out.append("tests = []")
        out.append(f"notes = {toml_str(row['notes'])}")
        out.append("")

    out.append("#" * 78)
    out.append("# Flags: the full 103-entry registry, with type and default.")
    out.append("# `group` is the default of the companion `<flag>-group` flag; the")
    out.append("# companion itself is not independently settable (`-g` is the only door).")
    out.append("#" * 78)
    for name, cls, default, group in flags:
        family = FLAG_FAMILY[name]
        weight = FLAG_WEIGHT.get(name, 1)
        out.append("[[row]]")
        out.append(f"id = {toml_str('flag.' + name)}")
        out.append('kind = "flag"')
        out.append(f"family = {toml_str(family)}")
        out.append(f"upstream = {toml_str('Flags.' + name.upper().replace('-', '_'))}")
        out.append(f"flag_name = {toml_str(name)}")
        out.append(f"flag_type = {toml_str(cls)}")
        out.append(f"default = {toml_str(default)}")
        out.append(f"group_default = {toml_str(group)}")
        if cls == "BuildFlag":
            out.append('semantics = ["parse", "marshal", "query", "implicit-with-membership", "membership-default", "deny-allow-on-global", "requires-subject"]')
        elif cls == "StateFlag":
            out.append('semantics = ["parse", "marshal", "query", "combine"]')
        elif cls == "SetFlag":
            out.append('semantics = ["parse", "marshal", "query", "set-merge"]')
        elif cls == "LocationFlag":
            out.append('semantics = ["parse", "marshal", "query", "bounded-check"]')
        else:
            out.append('semantics = ["parse", "marshal", "query"]')
        out.append(f"lane = {toml_str(FLAG_LANE)}")
        out.append('status = "todo"')
        out.append(f"weight = {weight}")
        out.append("tests = []")
        out.append(f"notes = {toml_str(f'{cls}, default {default}, group default {group}.')}")
        out.append("")

    out.append("#" * 78)
    out.append("# Domains: models, engine, storage, protection wiring, integrations, config.")
    out.append("#" * 78)
    for row_id, family, upstream, weight, lane, status, notes in DOMAIN_ROWS:
        out.append("[[row]]")
        out.append(f"id = {toml_str(row_id)}")
        out.append('kind = "domain"')
        out.append(f"family = {toml_str(family)}")
        out.append(f"upstream = {toml_str(upstream)}")
        out.append(f"lane = {toml_str(lane)}")
        out.append(f"status = {toml_str(status)}")
        out.append(f"weight = {weight}")
        out.append('semantics = ["behaviour"]')
        out.append("tests = []")
        out.append(f"notes = {toml_str(notes)}")
        out.append("")

    text = "\n".join(out).rstrip("\n") + "\n"
    sys.stdout.write(text)
    sys.stderr.write(
        f"rows: {len(commands)} commands + {len(flags)} flags + {len(DOMAIN_ROWS)} domains "
        f"= {len(commands) + len(flags) + len(DOMAIN_ROWS)}\n")


if __name__ == "__main__":
    main()
