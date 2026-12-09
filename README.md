# sunrise-worldguard

A first-party, WorldGuard-parity region protection engine for Sunrise servers.

This is the **engine**: regions, flags, resolution, queries, sessions, storage
and the `/rg` command surface, with no game types in it. The adapter that turns
game hooks into protection calls lives with the mod and talks to this crate
through `adapter::ProtectionCheck`.

Status: **seam only**. The contract types compile and are tested; no flag, no
command and no query is implemented yet. Parity is **0 % weighted** of 191 ledger rows.

## Documents

| File | What it is |
|---|---|
| `PARITY_AUDIT.md` | what upstream WorldGuard 7.0.22 does, cited file:line, and what parity costs |
| `PARITY_LEDGER.toml` | 191 rows: 45 commands, 103 flags, 43 domain areas, each with an owning lane |
| `parity/README.md` | ledger schema and scoring rules |
| `MASTERPLAN.md` | architecture, waves, disjoint file ownership, Wave-1 dispatch briefs |

## Verify

```sh
export CARGO_TARGET_DIR=/srv/build/t3-target/worldguard
cargo check --all-targets
cargo test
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
src/protection/     cause attribution and the event-to-flag wiring
src/adapter/        the game-side seam
```

Every file above has exactly one owning lane. See `MASTERPLAN.md` §6.
