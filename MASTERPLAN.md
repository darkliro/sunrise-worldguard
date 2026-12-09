# Masterplan: WorldGuard 7.0.22 parity for `sunrise-worldguard`

Status: planning document, 2026-12-09.
Baseline: `PARITY_AUDIT.md` (0 % weighted, 0 % implemented).
Ledger: `PARITY_LEDGER.toml`, **191 rows** (45 commands, 103 flags, 43 domains),
every row carrying an owning lane.

The plan freezes one small seam, then runs wide, disjoint lanes. No lane edits a
file it does not own, and no lane starts before the seam compiles.

---

## 1. What "parity" means here

"100 %" is defined against the **ledger**, not against the Java class graph.

### Required

1. All **43 leaf commands** plus the two group nodes exist with their upstream
   root names, aliases, usage text, letter flags and permission nodes.
2. All **103 flags** exist with the upstream name, type, default, group default,
   parse/marshal round-trip and query semantics.
3. All **43 domain rows** are `done`: region shapes, containment and overlap,
   ordering, domains, association, index, cache, resolver, query sets, manager,
   session handlers, permission model, storage round-trip, protection wiring,
   integrations and configuration.
4. Resolution is **bit-for-bit equivalent** on the 93 scenarios encoded in
   upstream `FlagValueCalculatorTest`, plus the 31 in `ApplicableRegionSetTest`
   and the 12 in the region/priority/overlap tests.
5. Storage imports an existing `regions.yml` without loss and exports one
   upstream can read.
6. Every denial is reported with an equivalent message and never silently
   allowed.

### Definition of done for one ledger row

- implementation in the owning lane's files;
- at least one automated test named in the row's `tests`, and the row marked
  `done` only then;
- a fixture or table test for anything whose upstream behaviour is non-obvious;
- if the row is `platform`, the Sunrise mechanism it uses is named in `notes`
  and exercised by the same test.

`python3 tools/parity_check.py` enforces the paperwork (schema, unique ids,
declared lane, `done` ⇒ test) and prints the score.

### Platform substitutions, declared

| Upstream | Sunrise |
|---|---|
| Bukkit events + scheduler | `sunrise-mod-api` hooks (`left_click_block`, `right_click_block`, `block_use_item_on`, `entity_interact`, `explosion_start`, …) and the level tick |
| Bukkit permission plugin | `sunrise-permissions`: `PermissionSubject::has_permission_in`, `ContextCalculator` |
| WorldEdit `Region`/`RegionSelector` | `sunrise-worldedit` selection model; the `ProtectionCheck` trait is the reverse seam |
| `java.awt.geom.Area` | in-tree even-odd polygon clipping over integer coordinates |
| `regions.yml` as the live format | native store, YAML import/export for migration |
| Java chat components | mod-api `Text` components |
| Offline name/UUID cache | Sunrise profile lookup |

### Explicit non-goals

- Binary or API compatibility with the Java plugin; loading Java region types.
- SQL storage drivers (`/rg migratedb <sql>` refuses, loudly).
- Byte-identical message colour codes or `HashSet` iteration order for
  equal-priority siblings.
- Reimplementing `/wg report`, `/wg profile` beyond a plain text report.
- Chest-sign locking until a separate decision (row stays `todo`, see W5-B).

---

## 2. Operating principles

1. **Port the oracle, do not redesign it.** The resolver's oddities are load
   bearing. Any deliberate deviation is recorded in the row's `notes` with a
   test that pins the new behaviour.
2. **Seam first, then fan out.** One commit lands the types and traits; every
   lane after it touches only its own files.
3. **Deterministic orderings only.** Where upstream relies on `HashSet` order,
   we pick a documented tiebreak (region id, ascending) and test it.
4. **No silent fallbacks.** An unknown storage type, an unknown flag, a failed
   load or a missing capability must produce a typed error, never a permissive
   default.
5. **Server authoritative.** Bypass, limits and permissions are decided
   server-side; nothing is inferred from a client.

---

## 3. Target architecture

```
sunrise-worldguard/
  Cargo.toml                  # ARCH, frozen
  src/lib.rs                  # ARCH, frozen: module tree + re-exports
  src/error.rs                # ARCH, frozen: Error enum
  src/ids.rs                  # ARCH, frozen: RegionId, WorldId
  src/geom.rs                 # ARCH, frozen: BlockPos=Aabb/ChunkPos helpers
  src/flag/state.rs           # ARCH, frozen: State, RegionGroup, Association
  src/flag/mod.rs             # W1-A
  src/flag/parse.rs           # W1-A
  src/region/shape.rs         # ARCH seeds, W1-B owns: Shape enum + accessors
  src/region/contains.rs      # W1-B
  src/region/overlap.rs       # W1-B
  src/domain.rs               # W1-C
  src/order.rs                # W1-C
  src/index/mod.rs            # ARCH, frozen: RegionIndex trait
  src/index/spatial.rs        # W1-D
  src/index/cache.rs          # W2-B
  src/config.rs               # W1-E
  src/store/mod.rs            # ARCH, frozen: RegionStore/RegionRecord
  src/store/native.rs         # W1-F
  src/store/yaml.rs           # W1-F
  src/store/migrate.rs        # W5-A
  src/resolve.rs              # W2-A
  src/query.rs                # ARCH, frozen: ApplicableRegionSet + virtual sets
  src/query_impl.rs           # W2-B: RegionQuery
  src/manager.rs              # W2-C
  src/session/mod.rs          # W2-D: MoveType + module declarations
  src/session/engine.rs       # W2-D
  src/session/handler.rs      # W2-D
  src/permission.rs           # W2-E
  src/command/mod.rs          # ARCH, frozen: Command trait + registry
  src/command/args.rs         # ARCH, frozen: tokenizer + letter flags
  src/command/lifecycle.rs    # W3-A
  src/command/inspect.rs      # W3-B
  src/command/flag.rs         # W3-C
  src/command/hierarchy.rs    # W3-D
  src/command/members.rs      # W3-D
  src/command/admin.rs        # W3-E
  src/command/general.rs      # W3-F
  src/command/debug.rs        # W3-F
  src/protection/mod.rs       # W4-A (owns the module declaration)
  src/protection/attribution.rs # W4-A
  src/protection/block.rs     # W4-A
  src/protection/entity.rs    # W4-B
  src/protection/player_state.rs # W4-B
  src/protection/environment.rs  # W4-C
  src/protection/chat.rs      # W4-E
  src/adapter/mod.rs          # W4-D
  src/adapter/worldedit.rs    # W4-D
  src/adapter/permissions.rs  # W4-D
  src/adapter/world.rs        # W4-D
  src/blacklist.rs            # W5-B
  src/chest.rs                # W5-B
  tests/<lane>.rs             # owning lane
  docs/                       # W5-D
  tools/parity_check.py       # ARCH, frozen
  tools/gen_ledger.py         # ARCH, frozen
  parity/README.md            # ARCH, frozen
```

### 3.1 Frozen contracts

These are the interfaces every lane codes against. Changing one is an ARCH
decision and a coordinated commit; a lane that needs a change asks, it does not
edit.

- **`RegionId`** — validated, normalised (lowercased) newtype, `Display`able,
  `Ord` for deterministic tiebreaks.
- **`Shape`** — `Cuboid { min, max } | Poly2d { points: &[IVec2], min_y, max_y }
  | Global`, plus `bounds()`, `volume()`, `points()`. Containment and overlap
  live beside it, in W1-B's files.
- **`State` / `RegionGroup` / `Association`** — the value algebra:
  `combine(&[Option<State>]) -> Option<State>`, `test(..) -> bool`,
  `RegionGroup::contains(Association) -> bool`.
- **`RegionIndex`** — `get`, `insert`, `remove(strategy)`, `touching(pos, &mut
  impl FnMut(&ProtectedRegion))`, `intersecting(&Shape, &mut ...)`, `dirty`.
- **`ApplicableRegionSet`** — `query_state`, `query_value`, `query_all_values`,
  `query_map_value`, `membership`, `is_virtual`, and iteration in normative
  order.
- **`RegionStore`** — `load(world) -> Result<Vec<RegionRecord>>`,
  `save(world, &[RegionRecord])`.
- **`Command`** — `spec() -> &CommandSpec` (root, aliases, usage, letter flags,
  permission, min/max args) and `run(&Context) -> Result<Reply, Error>`.
- **`ProtectionCheck`** — the seam `sunrise-worldedit` already declares
  (`src/world.rs:88`): `can_edit(player, world, pos)` and
  `can_edit_region(player, world, min, max)`. The adapter implements it by
  querying `testBuild` for every corner and rejects the whole operation on the
  first refusal.

### 3.2 Deliberate differences from upstream

| Area | Upstream | Here | Why |
|---|---|---|---|
| Equal-priority ordering | `HashSet` order | region id ascending | determinism and reproducible tests |
| Async | thread pool + `AsyncCommandBuilder` | synchronous, tick-bounded | no background mutation of live region data |
| Chunk index | lazily filled thread pool | built eagerly, invalidated on change | same query sets, no timing window |
| Text | Java components | mod-api `Text` | platform |

---

## 4. Waves

### Wave 0 — seam (ARCH; landed with this document)

`Cargo.toml`, `src/lib.rs`, `src/error.rs`, `src/ids.rs`, `src/geom.rs`,
`src/flag/state.rs`, `src/region/shape.rs` (types), `src/index/mod.rs`,
`src/query.rs`, `src/store/mod.rs`, `src/session/mod.rs`, `src/command/mod.rs`,
`src/command/args.rs`, `src/adapter/mod.rs`, plus the empty lane files and a
`cargo check` + `cargo test` that passes.

Exit criteria: `cargo check` clean, contract unit tests green (id validation,
state algebra, argument tokenizer, shape bounds).

### Wave 1 — six parallel lanes, no shared files

| Lane | Owns | Ledger rows | Weight | Notes |
|---|---|---|---:|---|
| **W1-A** | `src/flag/mod.rs`, `src/flag/parse.rs`, `tests/flags_parse.rs` | 103 flags | 146 | mechanical: one recipe per flag class, a table test per type |
| **W1-B** | `src/region/contains.rs`, `src/region/overlap.rs`, `tests/shapes.rs` | 6 | 21 | polygon containment and exact overlap; hardest single file |
| **W1-C** | `src/domain.rs`, `src/order.rs`, `tests/domain_order.rs` | 5 | 21 | ordering + domains + association |
| **W1-D** | `src/index/spatial.rs`, `tests/index_spatial.rs` | 2 | 7 | R-tree + removal strategies |
| **W1-E** | `src/config.rs`, `tests/config.rs` | 1 | 4 | 122 keys, defaults, inheritance |
| **W1-F** | `src/store/native.rs`, `src/store/yaml.rs`, `tests/store_roundtrip.rs` | 1 | 4 | lossless YAML import/export |

Total Wave 1: **118 of 191 rows**, 203 of 387 weight.

W1-A is mechanical and can absorb a second worker on the *test* file only
(`tests/flags_parse.rs` split by family) without touching `src`.

### Wave 2 — engine (5 lanes)

| Lane | Owns | Ledger rows | Depends on |
|---|---|---|---|
| **W2-A** | `src/resolve.rs`, `tests/resolve.rs` | 5 | W1-A, W1-C |
| **W2-B** | `src/query_impl.rs`, `src/index/cache.rs`, `tests/query.rs` | 4 | W1-B, W1-D, W2-A |
| **W2-C** | `src/manager.rs`, `tests/manager.rs` | 1 | W1-D, W1-F, W2-B |
| **W2-D** | `src/session/engine.rs`, `src/session/handler.rs`, `tests/session.rs` | 2 | W2-B |
| **W2-E** | `src/permission.rs`, `tests/permission.rs` | 1 | `sunrise-permissions` API |

W2-A is the critical path: port `FlagValueCalculator` **against the 93 upstream
test scenarios**, then delete the temporary scaffolding. No other lane may
"fix" resolution locally.

**Gate:** W2-E and the permissions half of W4-D cannot be finished while
`sunrise-permissions/src/api/mod.rs` is still a placeholder
(`//! Parity workstream placeholder; owned by its lane.`). That is an external
dependency, reported to the parent, not something this plan fixes.

### Wave 3 — commands (6 lanes, fully parallel after Wave 2)

| Lane | Owns | Rows | Notes |
|---|---|---:|---|
| **W3-A** | `src/command/lifecycle.rs` | 8 | `define` `redefine` `claim` `remove` `load` `save` + `/rg` node |
| **W3-B** | `src/command/inspect.rs` | 5 | `info` `list` `flags` `select` `teleport` |
| **W3-C** | `src/command/flag.rs` | 1 | the `flag` grammar is the fiddliest parser in the surface |
| **W3-D** | `src/command/hierarchy.rs`, `src/command/members.rs` | 7 | priority, parent, add/remove owner/member, `toggle-bypass` |
| **W3-E** | `src/command/admin.rs` | 11 | version/reload/report/profile/running/debug/migrate* |
| **W3-F** | `src/command/general.rs`, `src/command/debug.rs` | 13 | `/wg` roots and `test*` simulators |

Every command lane writes its own test file. Message text is asserted as a
substring, never as a formatted line.

### Wave 4 — protection wiring (5 lanes)

| Lane | Owns | Rows | Notes |
|---|---|---:|---|
| **W4-A** | `src/protection/mod.rs`, `attribution.rs`, `block.rs` | 2 | cause model first; every other lane consumes it |
| **W4-B** | `src/protection/entity.rs`, `player_state.rs` | 2 | |
| **W4-C** | `src/protection/environment.rs` | 1 | |
| **W4-D** | `src/adapter/**` | 4 | `ProtectionCheck`, hooks, permissions, spawn protection |
| **W4-E** | `src/protection/chat.rs` | 1 | |

W4-A's attribution table is a *contract*: it names which root causes exist and
which are whitelisted. W4-B/C/E code against it; they do not add causes.

The adapter is a separate crate in practice (it lives in `sunrise-gameplay`
alongside the WorldEdit adapter) and depends on this one. It must implement the
`ProtectionCheck` trait structurally, so the two crates never need to depend on
each other's internals.

### Wave 5 — closure

| Lane | Owns | Rows |
|---|---|---:|
| **W5-A** | `src/store/migrate.rs`, `tests/migrate.rs` | 2 |
| **W5-B** | `src/blacklist.rs`, `src/chest.rs`, `tests/blacklist_chest.rs` | 2 |
| **W5-D** | `docs/**` | 1 |

W5-D publishes usage, aliases, permission nodes and the flag reference.

---

## 5. Dependency graph

```
Wave 0 (seam)
   |
   +-- W1-A flags ------+
   +-- W1-B shapes -----+-- W2-A resolver -- W2-B query -- W2-C manager --+
   +-- W1-C order ------+                     |                           |
   +-- W1-D index ------+                     +-- W2-D session            |
   +-- W1-E config                            |                           |
   +-- W1-F store --------------------------- +---------------------------+
                                                                          |
                                     W3-A..W3-F commands -----------------+
                                                                          |
                                     W4-A attribution -> W4-B/C/E -------+
                                     W4-D adapter -----------------------+
                                                                          |
                                     W5-A/B/D closure -------------------+
```

Wave 1 runs six lanes concurrently. Wave 2 collapses to two serial steps
(resolver, then query/manager/session). Wave 3 is six concurrent lanes. Wave 4
is one serial lane (attribution) then four concurrent.

With 6 parallel workers the indicative shape is: Wave 1 ≈ 1 unit, Wave 2 ≈ 1.5,
Wave 3 ≈ 1, Wave 4 ≈ 1, Wave 5 ≈ 0.5.

---

## 6. Parallelisation rules

1. **One owner per file.** The table above is exhaustive; a lane that needs a
   change outside its files asks ARCH.
2. **No lane edits the frozen contracts**: `Cargo.toml`, `lib.rs`, `error.rs`,
   `ids.rs`, `geom.rs`, `flag/state.rs`, `index/mod.rs`, `query.rs`,
   `store/mod.rs`, `command/mod.rs`, `command/args.rs`, `adapter/mod.rs`,
   `config.rs`'s existing fields, `region/mod.rs`, `region/shape.rs`'s type,
   the `PARITY_LEDGER.toml` schema, or `tools/**`. Exports are pre-declared for
   every planned module so nobody needs to add one.
   `session/mod.rs`, `protection/mod.rs` and every lane file are **not** frozen:
   their owner may restructure them freely.
3. **Ledger rows are edited by their owner only**, and only to move `status`,
   add `tests`, or correct `notes`. Ids and lanes are ARCH-owned.
4. **Merge order is dependency order**, not completion order.
5. **A lane that finds an upstream behaviour the ledger omits** reports it to
   ARCH; ARCH adds the row. It does not start the work.
6. **Tests are per-lane files** (`tests/<lane>.rs`). Shared fixtures are built
   from `src` public API, not from a shared module.

### Review

- Every lane lands as its own commit series; ARCH reviews the seam files, a peer
  lane reviews the rest.
- The reviewer runs `cargo test` and `python3 tools/parity_check.py`, and checks
  that the row's `tests` entry actually exists.

---

## 7. Parity measurement

`tools/parity_check.py`:

- validates schema, unique ids, declared lanes, `1..=5` weights, known statuses,
  and `done` ⇒ a test reference;
- refuses an inventory that drifts from 45 / 103 / 43;
- prints a per-lane dashboard and the weighted score
  (`done=1, partial=0.5, todo/platform/out-of-scope=0`).

`tools/gen_ledger.py` regenerates the command and flag rows from a shallow clone
of the oracle. When upstream moves, the generator's assertions fail on the first
new or renamed flag — that is the signal to update the ledger deliberately.

Targets: Wave 1 ≥ 55 % weighted, Wave 2 ≥ 70 %, Wave 3 ≥ 85 %, Wave 4 ≥ 97 %,
Wave 5 = **100 %** with 191/191 rows `done` or explicitly `out-of-scope`.

---

## 8. Risks

| Risk | Mitigation |
|---|---|
| Resolver diverges on edge cases | Port the 93 upstream scenarios as data-driven tests before optimising; W2-A is a single-owner critical path |
| Event attribution wrong | W4-A lands the cause table + tests before any flag wiring; every later lane only reads it |
| Polygon overlap inexact | Test against generated integer polygons with known intersections; property test symmetry and idempotence |
| Bypass checked inside the engine | `RegionQuery` is documented as bypass-free; the adapter is the only place bypass is read, and a test asserts `ProtectionCheck` honours it |
| Stale query cache | Cache lives behind one invalidate-on-mutation hook; test mutate-then-query in the same tick |
| `sunrise-permissions` API is a placeholder | W2-E/W4-D gated; report to parent rather than inventing a local permission shim |
| YAML import loses data | Round-trip the upstream sample fixtures verbatim; unknown keys preserved |
| Lane drift in ledger | Checker fails on inventory drift and on `done` without a test |

---

## 9. Wave-1 dispatch briefs

Each lane below is ready to start as soon as Wave 0 compiles. "Ready" means: the
files exist, the types it needs are frozen, and no other lane touches its files.

### W1-A — flag registry and codecs (mechanical)

- Files: `src/flag/mod.rs`, `src/flag/parse.rs`, `tests/flags_parse.rs`.
- Build: `FlagSpec { name, kind, default, group_default, parser }`, a static
  registry of all 103 entries with the exact names/defaults from the ledger, and
  `parse`/`marshal` per class. `fuzzy_match` strips `-` and compares
  case-insensitively, exact match only.
- Do not implement resolution; that is W2-A.
- Tests: one row per flag asserting name/type/default/group default; per-class
  round-trip (`allow|deny|none`, booleans, comma sets, `here`, `x,y,z`,
  registry ids); `fuzzy_match("blockplace") == block-place`.
- Done when: all 103 ledger `flag.*` rows have `tests` pointing at this file and
  the flag count test passes.

### W1-B — shapes, containment, overlap

- Files: `src/region/contains.rs`, `src/region/overlap.rs`, `tests/shapes.rs`.
- Cuboid: `min <= p < max+1`, inclusive bounds, saturated volume.
- Poly2d: the upstream scanline with vertex-equal shortcut, on-edge
  `crossproduct == 0` acceptance, `crossproduct < 0 && x1 != target` flip, and
  the `min-y..max-y` slab guard. Port the algorithm, do not "improve" it.
- Global: contains nothing; excluded from overlap results.
- Overlap: bbox reject, then exact polygon intersection (even-odd clipping), plus
  `intersectsBoundingBox` parity for cuboid-cuboid.
- Tests: table-driven points on the boundary, just inside, just outside, on an
  edge, on a vertex, and a self-touching polygon; overlap symmetry.

### W1-C — ordering, domains, association

- Files: `src/domain.rs`, `src/order.rs`, `tests/domain_order.rs`.
- `Domain`: names, UUIDs, groups; union membership; owner implies member.
- Ordering: descending priority, child before parent, deterministic id tiebreak;
  property test that no parent ever precedes its child.
- Association: `OWNER|MEMBER|NON_MEMBER` for one region; set-level association
  returns `OWNER` only when the player owns a region at the maximum priority
  (when `use_max_priority_association`), else `NON_MEMBER`; the global region is
  `OWNER` only for an empty source set.
- Tests: the upstream `getMembership` scenario names, transcribed.

### W1-D — spatial index

- Files: `src/index/spatial.rs`, `tests/index_spatial.rs`.
- Priority-ordered bounding-box tree with `touching(pos)` and
  `intersecting(&Shape)`, rebuild-on-dirty, and the two removal strategies
  delegated to the id map passed in.
- Tests: identical sets versus a brute-force scan over random region sets
  (fixed seed), and removal-strategy behaviour.

### W1-E — configuration

- Files: `src/config.rs`, `tests/config.rs`.
- One field per upstream key with the upstream default, grouped as in the audit
  §12, plus world→global inheritance and typed accessors.
- Tests: default snapshot, per-key override, inheritance, and a test that every
  upstream key name appears in the struct (name list generated once).

### W1-F — storage

- Files: `src/store/native.rs`, `src/store/yaml.rs`, `tests/store_roundtrip.rs`.
- Native record encode/decode; YAML import of the upstream schema
  (`type`, `min`, `max`, `min-y`, `max-y`, `points`, `priority`, `flags`,
  `owners`, `members`, `parent`) with parent resolved in a second pass and
  unknown keys preserved; YAML export that upstream can read back.
- Tests: round-trip a fixture containing one region of each type, one with a
  parent, one with every flag class, and one with unknown keys.

---

## 10. Open decisions for the owner

1. **Chest-sign locking** (`integration.chest-protection`): port, or refuse and
   remove the row? Recommendation: refuse; it is legacy Bukkit behaviour with no
   Sunrise idiom, and the row is weight 1.
2. **SQL stores**: confirm `out-of-scope`. Recommendation: yes, with an explicit
   `/rg migratedb` refusal message.
3. **`/rg claim` groups**: upstream grants via permission groups
   (`maxRegionCountPerPlayer` overrides per group). Confirm that
   `sunrise-permissions` is the only source of those groups.
4. **Native region file format**: JSON, TOML, or postcard? Recommendation:
   postcard with a versioned header, plus YAML import/export, matching the
   WorldEdit sibling's choice.
