# WorldGuard parity audit — 2026-12-09

Scope: **EngineHub WorldGuard 7.0.22-SNAPSHOT**, the Java plugin's region engine,
flag system, command surface and Bukkit protection wiring.

Oracle: `https://github.com/EngineHub/WorldGuard` at commit
`b1a75d0e73bd6fc16583247b96f6a7449a3df5ed` (2026-12-08), shallow clone read-only
at `/tmp/upstream-worldguard`. Every claim below is cited to `file:line` in that
clone, or marked **assumed**.

Audit target: `sunrise-worldguard`, the new first-party crate. The Sunrise side
of the seam is `ProtectionCheck` in `sunrise-worldedit/src/world.rs:88` and the
`sunrise-mod-api` hook surface.

Percentages are estimates, not a mechanical pass rate. This audit was written
before any Sunrise code existed, so **implementation parity is 0 %**: the audit
characterises what has to be built, and the ledger scores progress from here.

## Headline

| Measure | Result |
|---|---|
| Upstream Java (all modules, tests excluded) | **≈ 44 000 LOC / 310 files** |
| Upstream core module (main) | 28 292 LOC / 224 files |
| Upstream Bukkit module (main) | 15 640 LOC / 85 files |
| Upstream core tests | 4 481 LOC / 19 files / **152 `@Test`** |
| Region types | **3** (`cuboid`, `poly2d`, `global`) + third-party |
| Registered flags | **103**, using **9** of the 19 defined flag classes |
| Registered commands | **45 methods** = 43 leaves + 2 group nodes |
| Protection event handlers | **156 `@EventHandler`** across **22 listeners** |
| Default session handlers | **14**, in a fixed order |
| Declared world configuration settings | **122** |
| Sunrise implementation of any of the above | **0** |

Weighted parity today: **0 %**. Four rows are scoped `platform` and two are
documented refusals; neither scores until it is delivered, so the ledger starts
at zero and only moves when code lands.

## 1. Oracle anatomy

`worldguard-core` is the platform-independent engine; `worldguard-bukkit` is the
Bukkit/Paper adapter; `worldguard-libs` is a shaded-dependency shim.

| Package (`worldguard-core/.../worldguard/`) | Files | LOC |
|---|---:|---:|
| `protection.managers` (store, index, migrations) | 21 | 5 378 |
| `protection.flags` (103 flags, 19 classes) | 25 | 3 014 |
| `protection.regions` (shapes, query, cache) | 10 | 2 311 |
| `commands` (`/rg`, `/wg`, general) | 16 | 4 480 |
| `blacklist` | 44 | 2 959 |
| `util` | 30 | 2 758 |
| `session` (handlers) | 21 | 2 141 |
| `domains` | 5 | 934 |
| `internal` (permission model) | 7 | 715 |
| `config` | 4 | 705 |
| `chest` | 2 | 191 |

Three structural facts drive the whole plan:

1. **The engine never touches Bukkit.** `worldguard-core` depends on
   `worldedit-core` only (`worldguard-core/build.gradle.kts:13`). Every platform
   action arrives through `World`, `Location`, `Actor`, `LocalPlayer`. That is
   already the shape of a Rust engine crate plus a thin adapter.
2. **The Bukkit module normalises events.** 156 `@EventHandler` methods collapse
   into eight delegate events (`event/block/*`, `event/entity/*`,
   `event/inventory/UseItemEvent`, `event/player/ProcessPlayerEvent`), and
   `RegionProtectionListener` (9 handlers) applies every region flag to those
   eight. We should port the eight, not the 156.
3. **The engine is deterministic and testable.** `worldguard-core` has 152
   `@Test` methods, 93 of them in `FlagValueCalculatorTest.java`, which pins the
   resolver's exact behaviour. That file is our behaviour oracle.

## 2. Region model

`RegionType` has exactly three values, and the wire/storage names matter:
`cuboid`, `poly2d`, `global` (`protection/regions/RegionType.java:25-31`).

| Type | Class | Geometry | `contains` |
|---|---|---|---|
| `cuboid` | `ProtectedCuboidRegion` | axis-aligned inclusive box | `min <= p < max+1` on x, y, z (`:130-137`) |
| `poly2d` | `ProtectedPolygonalRegion` | XZ polygon + `[min-y, max-y]` slab | exact scanline + cross-product, edge and vertex hits count (`:102-155`) |
| `global` | `GlobalProtectedRegion` | none | always `false` (`:80-84`); handled separately |

Details that cost parity if missed:

- **Ids.** `^[A-Za-z0-9_,'\-+/]{1,}$` (`ProtectedRegion.java:57`), then
  `Normal.normalize` lowercases (`:85`). Storage keys and lookups use the
  normalised form.
- **The global region is identified by id, not class.** Resolution asks whether
  `region.getId().equals("__global__")` (`FlagValueCalculator.java:462,486`) and
  `RegionManager` fetches `index.get("__global__")` (`RegionManager.java:320,354`).
  A `global`-type region with any other id is a *non-physical region that contains
  nothing* — it is not the global region.
- **Global priority is `i32::MIN` regardless of the stored value**
  (`FlagValueCalculator.java:461-467`).
- **Inheritance is a single parent chain**, cycle-checked at set time
  (`ProtectedRegion.java:195-216`), traversed child→parent for flag lookup.
- **Overlap is exact, not bounding-box.** `getIntersectingRegions` rejects on the
  box then intersects `java.awt.geom.Area` polygons (`:565-604`); non-physical
  regions are skipped entirely (`:566`).
- **`volume()` saturates.** Cuboid volume returns `i32::MAX` instead of
  overflowing (`ProtectedCuboidRegion.java:163-173`); `/rg claim` compares that
  against `maxClaimVolume`.

## 3. Spatial index and ordering

Upstream's default index stack is
`ChunkHashTable(PriorityRTreeIndex(HashMapIndex))`
(`protection/managers/RegionContainerImpl.java:64`):

- `HashMapIndex` — id→region map, plus `RemovalStrategy`
  (`UNREMOVE_CHILDREN` clears `child.parent`, `REMOVE_CHILDREN` deletes the
  subtree) and dirty/difference tracking.
- `PriorityRTreeIndex` — an STR-tree over region bounding boxes, rebuilt when
  dirty, iterating highest priority first (`:63-84`).
- `ChunkHashTable` — a lazily built, per-chunk cache over the R-tree, refilled on
  a small thread pool and rebuilt wholesale on change
  (`ChunkHashTable.java:93-142`). This is a *performance* structure, not a
  semantic one.

Parity requirement: `applyContaining(pos)` and `applyIntersecting(region)` must
return the same **sets**. The chosen Rust structure is free; what is not free is
the ordering that consumers see.

Ordering comes from `NormativeOrders` (`protection/util/NormativeOrders.java:78-105`):
build a parent chain per region, index the result backwards so children land
before parents, then apply a **stable** sort by descending priority
(`:135-145`). Equal-priority siblings keep chain insertion order, which is
`HashSet` iteration order upstream — genuinely unspecified. Our version must pick
a deterministic tiebreak and document it, but must never let a parent precede its
child.

`QueryCache` (`protection/regions/QueryCache.java:33-40`) memoises the
`ApplicableRegionSet` per `(world, x, y, z)` and clears wholesale on any change.
`QueryOption` (`RegionQuery.java:500-582`) has three variants — `NONE`, `SORT`,
`COMPUTE_PARENTS` — and shares cached sets between them when the answer is
identical. `COMPUTE_PARENTS` is what every flag consumer uses.

## 4. Flag system

103 flags (`Flags.java:48-216`), one companion group flag each
(`Flag.java:57-71`). The companion is named `<flag>-group`, is **not** in the
registry (`SimpleFlagRegistry.java:57-91`), and is therefore only settable
through `-g` — `/rg flag id build-group members` does not resolve, because
`fuzzyMatchFlag` only strips hyphens and compares for equality
(`Flags.java:269-278`).

| Class | Count | Default | Input syntax |
|---|---:|---|---|
| `StateFlag` | 74 | `false`/`true` per flag | `allow`/`deny`/`none` |
| `BuildFlag` | 1 | `true` | as above, plus membership semantics |
| `BooleanFlag` | 3 | `null` | `true/false/yes/no/on/off/1/0` |
| `StringFlag` | 9 | `null` | free text, `\n` escapes, colour macros |
| `IntegerFlag` | 6 | `null` | integer |
| `DoubleFlag` | 2 | `null` | double |
| `SetFlag` | 4 | `null` | comma-separated sub-values |
| `LocationFlag` | 2 | `null` | `here` or `x,y,z[,yaw,pitch]` |
| `RegistryFlag` | 2 | `null` | registry id (`weather-lock`, `game-mode`); `deny-spawn` is a `SetFlag` of registry ids |

Flag families and their counts are the ledger's `family` field: `env` 24,
`block` 16, `player` 13, `entry` 12, `entity` 11, `explosion` 7, `grief` 5,
`chat` 5, `teleport` 3, `core` 2, `spawn` 2, `climate` 2, `meta` 1.

Two warnings are printed when a flag is set with a value: the BUILD warning for
`build`/`block-break`/`block-place`, and the override warning for `passthrough`
(`RegionCommands.java:555-565`).

Group defaults differ from `ALL` in exactly three places: `spawn` → `MEMBERS`,
`entry` and `exit` → `NON_MEMBERS` (`Flags.java:146,165,166`).
`RegionGroup` is `MEMBERS{member,owner}`, `OWNERS{owner}`, `NON_MEMBERS{non}`,
`NON_OWNERS{member,non}`, `ALL`, `NONE` (`flags/RegionGroup.java:31-36`).

## 5. Flag resolution engine

This is the heart, and the single most expensive thing to get exactly right.
`FlagValueCalculator` takes a list already sorted by `NormativeOrders` plus the
optional global region, and appends the global region last
(`FlagValueCalculator.java:71-78`).

### 5.1 The loop

`queryAllValues` (`:382-448`):

```
minimumPriority = i32::MIN
considered      = {}            // region -> value
ignoredParents  = {}
for region in [sorted regions..., global]:
    if priority(region) < minimumPriority: break      // list is descending
    if region in ignoredParents: continue
    value = effective_flag(region, flag, subject)      // walks parents
    if value is Some:
        minimumPriority = priority(region)
        if accept_one && no conflict strategy: return [value]
        considered[region] = value
    addParents(ignoredParents, region)                 // every ancestor
    // BUILD only:
    if priority != minimumPriority
       && flag.implicitly_set_with_membership()
       && effective(region, PASSTHROUGH, subject) != ALLOW:
        minimumPriority = priority
if considered.is_empty():
    if flag.uses_membership_as_default():
        match membership(subject) { FAIL => [], SUCCESS => [ALLOW] }
    return flag.default.map(|d| [d]).unwrap_or([])
return considered.values()
```

`accept_one` is disabled whenever `flag.has_conflict_strategy()`
(`:386-388`) — i.e. `StateFlag` — because the winner depends on all values.

### 5.2 `effective_flag`

Walks `region`, then its parent chain (`:485-541`). At each step, if the flag is
set, the **region group in force for that step** decides whether the value is
used: the group flag set on that step, else the group flag's default, else
"unset"; then `group.contains(association(subject, seen_so_far))`. With a `null`
subject, only groups containing `NON_MEMBER` apply (`:525-529`).

Two global-region special cases (`:486-503`):

- `PASSTHROUGH` on `__global__` returns `ALLOW` unless it is `DENY` *or*
  (`!= ALLOW` and the region has members/owners).
- Any `StateFlag` with `prevents_allow_on_global` (only `BUILD`) yields `ALLOW`
  as `None`: "you cannot allow BUILD on the global region".

### 5.3 Membership

`getMembership` (`:108-149`) is a separate, simpler pass that answers
`NO_REGIONS` / `SUCCESS` / `FAIL`, skipping regions that are `PASSTHROUGH=ALLOW`
and ignoring every region below the first counted priority.

### 5.4 BUILD

`BuildFlag` (`flags/BuildFlag.java`) is the only flag that is
`implicitly_set_with_membership`, `uses_membership_as_default`,
`prevents_allow_on_global` and `requires_subject`. Consequence: BUILD is denied
on a region the subject is not a member/owner of even though no one set it, and
`queryAllValues(BUILD)` with a `null` subject is a hard error (panic upstream,
`:391-393`).

`RegionQuery.testBuild` (`RegionQuery.java:159-253`) layers the action flag over
BUILD:

```
combine(deny_to_none(BUILD), extra_flags...) |> StateFlag::test
```

`DENY` on BUILD becomes `NONE`, so an action flag may **allow** where BUILD
denies, but BUILD `ALLOW` can never override an action `DENY`. This asymmetry is
explicitly "required for legacy reasons" (`:146-148`) and must be preserved.

### 5.5 State algebra

`StateFlag.combine` (`flags/StateFlag.java:147-166`): `DENY` wins immediately,
otherwise `ALLOW` if any, else `None`. `test` (`:125-138`) is `combine` plus
"must be `ALLOW`".

## 6. Protection query surface

`RegionQuery` (`protection/regions/RegionQuery.java`) is the only thing listeners
call: `testState`, `testBuild` (3 overloads including a `MapFlag` key),
`queryState`, `queryValue`, `queryMapValue` (2 overloads), `queryAllValues`.

Behaviour worth pinning:

- **Bypass is not checked here.** Every doc comment says so
  (`:150,186,265,286`). The caller must check it. Our adapter must keep that
  split or bypass will silently leak into `//set`.
- **A virtual set is always returned.** Regions disabled → `PermissiveRegionSet`
  (allows everything, `:42-108`); region data failed to load →
  `FailedLoadRegionSet` (denies everything, `:42-116`). Both answer flag queries
  without regions and expose `isVirtual`.
- **Wilderness is a set too.** An empty real set still has to answer every flag
  from defaults and membership rules; `AbstractRegionSet.queryState`
  (`:33-42`) is the shared path.
- **Caching is observable only as staleness.** The cache must be invalidated on
  any region mutation, including `setParent` and `setPriority`.

## 7. Command surface

45 `@Command` methods, 43 leaves + 2 group nodes; the plugin root is `/region`
(aliases `regions`, `rg`) plus `/worldguard` (`wg`)
(`commands/ProtectionCommands.java:38,42`).

| Family | Leaves | Commands |
|---|---:|---|
| lifecycle | 6 | `define` `redefine` `claim` `remove` `load` `save` |
| inspect | 5 | `info` `list` `flags` `select` `teleport` |
| flags | 1 | `flag` |
| hierarchy | 2 | `setpriority` `setparent` |
| members | 4 | `addmember` `addowner` `removemember` `removeowner` |
| admin | 11 | `version` `reload` `report` `profile` `stopprofile` `flushstates` `running` `debug` `migratedb` `migrateuuid` `migrateheights` |
| bypass | 1 | `toggle-bypass` |
| general | 9 | `god` `ungod` `heal` `slay` `locate` `stack` `stopfire` `allowfire` `stop-lag` |
| debug | 4 | `testbreak` `testplace` `testinteract` `testdamage` |

Grammar that is easy to lose:

- `define` takes `-w <world>`, `-n` (no owners), `-g` (global region) and an
  inline owner list (`RegionCommands.java:134-186`).
- `flag` takes `-w`, `-g <group>`, `-e` (empty value), `-h [page]` (open helper)
  and joins **all** remaining args into the value, so messages may contain
  spaces (`:510-655`). With no value and no `-g`, the flag **and its group** are
  cleared.
- `claim` is cuboid-only, refuses polygons, and enforces `maxClaimVolume`,
  `maxRegionCountPerPlayer`, `claimOnlyInsideExistingRegions` and
  `setParentOnClaim` (`:243-342`).
- `list` supports `-p <owner>`, `-n`, `-s`, `-i <filter>` and a page
  (`:446-508`).
- `remove` takes `-f` (force), `-u` (unload children) (`:809-856`).
- `teleport` takes `-c` (centre), `-s` (spawn point) (`:1157-1220`).

Permissions are a two-level pattern: `worldguard.region.<action>.own.<id>`,
`.member.<id>` or bare `.<id>` depending on the actor's relation to the region
(`internal/permission/RegionPermissionModel.java:186-205`). Non-player senders
bypass the pattern entirely (`:188-190`).

## 8. Session handlers

`AbstractSessionManager` registers 14 handlers in a fixed order
(`session/AbstractSessionManager.java:76-90`): `heal`, `feed`, `notify-enter`,
`notify-exit`, `entry`, `exit`, `farewell`, `greeting`, `game-mode`,
`invincibility`, `time-lock`, `weather-lock`, `god`, `water-breathing`.

Sessions run on a 20-tick delay, live 10 s in a cache, are reset on quit, and
cache the bypass decision per `(world, player)` (`:56-68`). `MoveType`
(`session/MoveType.java:29-37`) carries `cancellable` and `teleport` flags; entry
suppression depends on both.

## 9. Storage and migrations

`YamlRegionFile` (`protection/managers/storage/file/YamlRegionFile.java`) is the
default store, one `regions.yml` per world:

```yaml
regions:
  <id>:
    type: cuboid | poly2d | global | <fully-qualified class>
    min: {x,y,z}          # cuboid
    max: {x,y,z}
    min-y: <int>          # poly2d
    max-y: <int>
    points: [{x,z}, ...]
    priority: <int>
    flags: {<flag>: <marshalled value>}
    owners:  {players: [...], unique-ids: [...], groups: [...]}
    members: {players: [...], unique-ids: [...], groups: [...]}
    parent: <id>
```

(`:128-182` load, `:203-245` save.) Loading is tolerant: an unknown type or a
malformed flag logs and skips that region rather than failing the world
(`:140-166`). A missing `parent` is resolved in a second pass (`:175-180`).

SQL drivers exist (`protection/managers/storage/sql/**`) and three migrations:
name→UUID, world-height clamping, driver moves
(`protection/managers/migration/*`, invoked from
`commands/region/RegionCommands.java:979-1155`).

## 10. Event → flag map

156 `@EventHandler` across 22 listeners, normalised into 8 delegate events:

| Delegate | Produced by | Consumed by |
|---|---|---|
| `BreakBlockEvent` | block listener, entity listener | `RegionProtectionListener.onBreakBlock` |
| `PlaceBlockEvent` | block listener, entity listener | `onPlaceBlock` |
| `UseBlockEvent` | block+player listeners | `onUseBlock` |
| `SpawnEntityEvent` | entity listener | `onSpawnEntity` |
| `DestroyEntityEvent` | entity/hanging/vehicle listeners | `onDestroyEntity` |
| `UseEntityEvent` | entity/player listeners | `onUseEntity` |
| `DamageEntityEvent` | entity listener | `onDamageEntity` |
| `UseItemEvent` | inventory/player listeners | `RegionProtectionListener` |

The flag-set composition per action is where the subtlety lives. Examples worth
preserving verbatim:

- placing fire tests `[BLOCK_PLACE, LIGHTER, FIRE_SPREAD?, LAVA_FIRE?]`
  (`listener/RegionProtectionListener.java:183-193`);
- placing frosted ice adds `FROSTED_ICE_FORM` (`:197-199`);
- breaking with TNT adds `TNT` (`:224-226`);
- PvP clears the exemption when both sides are players and `PVP` is `DENY`
  (`:145-155`).

Every one of these is a `testBuild`, not a bare `testState` — that is what lets a
`lighter: allow` region permit a fire that a `build: deny` region would not.

## 11. Integrations

| Integration | Upstream mechanism | Sunrise seam | Status |
|---|---|---|---|
| WorldEdit selection | `WorldEditRegionConverter` (`protection/util/WorldEditRegionConverter.java`) | `sunrise-worldedit` selection + the `ProtectionCheck` trait | platform |
| Permissions / bypass | `RegionPermissionModel` + `worldguard.region.bypass.<world>` | `sunrise-permissions` `PermissionSubject::has_permission_in` | platform |
| Region contexts | LuckPerms WorldGuard context | `sunrise-permissions` `ContextCalculator` | platform |
| Spawn protection | `WorldGuardPlatform.getSpawnProtection` | level spawn-protection query | platform |
| Blacklist | `BlacklistListener` + `blacklist.yml` | native mod config | port |
| Chest locking | `ChestProtectionListener` + `[Private]` signs | decide: port or refuse | undecided |
| Region wand | `regionWand` config item + tool listener | item-use hook | platform |
| Build permissions | `BuildPermissionListener` (`worldguard.build.block.<mat>.place`) | permission node check in the block hook | port |

**Blocking dependency, recorded not scheduled:** `sunrise-permissions/src/api/mod.rs`
is a placeholder (`//! Parity workstream placeholder; owned by its lane.`), so the
bypass and context seams cannot be proven until that lane lands. The audit does
not widen scope to fix it; `integration.permissions` and
`integration.regions-context` stay `platform` and are gated on it.

## 12. Configuration surface

`WorldConfiguration` declares 122 world-level settings
(`config/WorldConfiguration.java:51-186`), grouped as:

| Group | Examples |
|---|---|
| Region system | `useRegions`, `highFreqFlags`, `boundedLocationFlags`, `useMaxPriorityAssociation` |
| Claims | `maxClaimVolume`, `maxRegionCountPerPlayer`, `claimOnlyInsideExistingRegions`, `setParentOnClaim` |
| Fire | `disableFireSpread`, `preventLavaFire`, `blockLighter`, `fireSpreadDisableToggle`, `allowedLavaSpreadOver` |
| Explosions | `blockTNTExplosions`, `blockCreeperExplosions`, `blockWitherSkullExplosions`, … |
| Damage | `disableFallDamage`, `disableLavaDamage`, `disableDrowningDamage`, `teleportOnVoid`, … |
| Growth | `disableGrassGrowth`, `disableLeafDecay`, `disableCropGrowth`, `disableSculkGrowth`, … |
| Weather | `disableThunder`, `disableWeather`, `alwaysRaining`, `alwaysThundering` |
| Spawning | `blockCreatureSpawn`, `allowTamedSpawns`, `strictEntitySpawn` |
| Build perms | `buildPermissions`, `buildPermissionDenyMessage` |

Every key is read through `getInt/getBoolean` with a default
(`BukkitWorldConfiguration.java:307-315` for the claim keys, as a sample). Parity
is per key: a config that silently ignores `useMaxPriorityAssociation` is a
behavioural divergence, not a cosmetic one.

## 13. Platform substitutions and non-goals

Declared, not smuggled:

| Upstream dependency | Sunrise replacement |
|---|---|
| Bukkit/Paper events and scheduler | `sunrise-mod-api` hooks + the level tick |
| Bukkit permission plugin | `sunrise-permissions` (`PermissionSubject`, `ContextCalculator`) |
| WorldEdit `Region`/`RegionSelector` | `sunrise-worldedit` selection model |
| `java.awt.geom.Area` polygon intersection | in-tree even-odd polygon clipping (exact, integer coordinates) |
| YAML (`regions.yml`) | native store; YAML import/export for migration |
| Java component/serialiser chat text | `Text` components via the mod API |
| Java `UUID` / offline-name cache | Sunrise profile/UUID lookup |

Non-goals: binary/API compatibility with the Java plugin, loading Java region
types, SQL storage drivers, exact `HashSet` iteration order for equal-priority
siblings, exact upstream message colour codes, `/wg report|profile` diagnostics
beyond a plain report.

## 14. Cost and risk

Rough size at parity, by lane family (judgement, **assumed** ±40 %):

| Area | LOC | Notes |
|---|---:|---|
| Flag type system + 103 flags | 1 600 | highly mechanical |
| Shapes, containment, overlap | 900 | polygon clipping is the risk |
| Ordering, domains, association | 700 | |
| Index + cache | 700 | |
| Resolver + query sets | 1 400 | the behaviour oracle is `FlagValueCalculatorTest` |
| Manager, store, YAML import | 1 200 | |
| Session engine + 14 handlers | 900 | |
| Permission model | 400 | gated on sunrise-permissions |
| Commands (43 leaves) | 2 600 | |
| Protection wiring (8 delegates → 22 listeners) | 2 200 | largest single risk |
| Config (122 keys) | 800 | |
| **Total** | **≈ 13 400** | vs 43 932 upstream (we drop Bukkit, SQL, blacklist UI, Java plumbing) |

Top risks, in order:

1. **Resolver exactness.** 93 upstream tests encode counter-intuitive rules
   (implicit BUILD, `minimumPriority` cutoffs, ignored ancestors, global-region
   PASSTHROUGH). A "reasonable" reimplementation will be wrong. Port the tests.
2. **Event attribution.** Which cause owns an action decides whether the check
   runs at all. Misattributing explosions or liquid flow silently disables
   protection.
3. **Exact polygon overlap.** `builtin` integer scanline plus `Area` intersection
   is the spec for `/rg claim` overlap and `getIntersectingRegions`.
4. **Bypass leakage.** If bypass is checked inside the engine, `ProtectionCheck`
   will honour it for `//set` and WorldEdit will edit protected land.
5. **Cache invalidation.** A stale `QueryOption` cache is invisible in tests that
   mutate then query in the same tick.

## 15. Baseline score

| Kind | Rows | Weighted score |
|---|---:|---:|
| Commands | 45 | 0 % |
| Flags | 103 | 0 % |
| Domains | 43 | 0 % |
| **Total** | **191** | **0 %** |

Reproduce with `python3 tools/parity_check.py`.
