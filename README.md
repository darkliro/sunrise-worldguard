# sunrise-worldguard

A first-party, WorldGuard-compatible region protection engine for Sunrise servers.

The crate holds regions, flags, resolution, queries, sessions, storage and the
`/rg` command surface, plus the `sunrise-plugin-sdk` 8.1.2 plugin adapter that
wires game events into protection checks.

## Plugin surface

- `WorldGuardPlugin::new()` returns the first-party `Plugin` implementation and
  registers the `WorldGuardService` service and the `/region` (`/rg`, `/wg`,
  `/worldguard`) command.
- On enable the plugin records each world's `WorldUuid` in the service and
  captures a generation-scoped `EffectOwner` from the `EffectHost`, when the
  host provides one. Denials emit particle and sound feedback through that
  host; disabling clears the owner and world UUIDs.
- `WorldGuardService` exposes region queries, selections, bypass state, and
  flag checks (`allows_block_change`, `allows_interaction`, `allows_flags`,
  `flag_is_allow`).

## Wired protection listeners

| SDK event | Enforced flags |
|---|---|
| `BlockBreakEvent` | `build` + `block-break` |
| `BlockPlaceEvent` | `build` + `block-place` |
| `PlayerInteractEvent` | `use` + `interact` |
| `EntityDamageByEntityEvent` | `pvp` |
| `EntityDamageEvent` | `invincible` (players), `mob-damage` (mob attackers) |
| `BlockExplodeEvent` | `tnt`, `other-explosion` |
| `EntityExplodeEvent` | `tnt` (TNT), `creeper-explosion` (creepers), `other-explosion` (everything else) |
| `BlockIgniteEvent` | `lighter` with `build` (players), `lava-fire` (lava source), `fire-spread` (other sources) |
| `BlockBurnEvent` | `fire-spread` |
| `BlockSpreadEvent` | `fire-spread` when the spread state is fire |
| `BlockFromToEvent` | `water-flow` for water, `lava-flow` for lava |

## Documents

| File | What it is |
|---|---|
| `PARITY_AUDIT.md` | what upstream WorldGuard 7.0.22 does, cited file:line, and compatibility gaps |
| `PARITY_LEDGER.toml` | 191 rows: 45 commands, 103 flags, 43 domain areas, each with an owning lane |
| `parity/README.md` | ledger schema and scoring rules |
| `MASTERPLAN.md` | architecture, waves, disjoint file ownership, Wave-1 dispatch briefs |

## Clean-room provenance

Clean-room implementation: zero upstream Java code is copied or vendored. The
crate is written from scratch against the Sunrise SDK and the behaviour
documented in upstream WorldGuard 7.0.22, and aims to be compatible with that
behaviour.

The `sunrise-plugin-sdk` dependency resolves from the pinned git tag `v8.1.2`,
so no local sibling checkout is required.

## Verify

```sh
export CARGO_TARGET_DIR=/srv/build/t3-target/worldguard
cargo check --all-targets
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
cargo fmt -- --check
python3 tools/parity_check.py
```

All of the above are required to be green before a lane may merge.

## Layout

```
src/lib.rs          frozen: module tree and re-exports
src/ids.rs          frozen: RegionId, WorldId
src/geom.rs         frozen: BlockPos, Aabb, chunk_of
src/region/         Region, Domains, RegionType; Shape; containment and overlap
src/flag/           State/RegionGroup/Association/FlagValue; the 103-flag registry
src/order.rs        normative ordering
src/domain.rs       owners, members, groups, association
src/index/          the region index and its query cache
src/resolve.rs      flag resolution
src/query.rs        frozen: ApplicableRegionSet and Subject
src/query_impl.rs   RegionQuery and the four sets
src/manager.rs      per-world region lifecycle
src/session/        per-player session and the 14 flag handlers
src/store/          native format, regions.yml import/export, migrations
src/command/        command specs, the argument parser and the families
src/sdk_plugin.rs   SDK 8.1.2 plugin surface and event-to-flag wiring
src/protection/     cause attribution and the event-to-flag wiring
src/adapter/        the game-side seam
```

Every file above has exactly one owning lane. See `MASTERPLAN.md` §6.
