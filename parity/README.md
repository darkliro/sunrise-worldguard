# Parity ledger schema

`PARITY_LEDGER.toml` is the definition of "WorldGuard parity" for this crate:
one `[[row]]` per unit of upstream behaviour that has to exist here. Progress is
the row count, not a percentile produced by hand.

Validate and score it with:

```sh
python3 tools/parity_check.py
```

Regenerate the command and flag rows from a shallow clone of upstream with:

```sh
python3 tools/gen_ledger.py --oracle /tmp/upstream-worldguard > PARITY_LEDGER.toml
```

The generator asserts the inventory it expects (45 command methods, 103 flags,
43 domain rows). A new or renamed upstream flag makes it fail loudly, which is
the signal to update the ledger deliberately rather than by accident.

## Row kinds

| `kind` | What it is | Count |
|---|---|---:|
| `command` | one `@Command` method in `worldguard-core/.../commands`, including the two group nodes | 45 |
| `flag` | one entry of the upstream flag registry | 103 |
| `domain` | a model, index, resolver, query, session, storage, protection, integration, config or docs area that is not a single command or flag | 43 |

## Fields

| Field | Required | Meaning |
|---|---|---|
| `id` | yes | stable, unique, `kind`-prefixed (`cmd.flag`, `flag.build`, `resolve.ordering`) |
| `kind` | yes | `command` \| `flag` \| `domain` |
| `family` | yes | grouping used by the dashboard: `block`, `env`, `resolve`, `index`, … |
| `upstream` | yes | the upstream symbol, command path or file that defines the behaviour |
| `lane` | yes | the owning lane from `MASTERPLAN.md`; the checker rejects an undeclared lane |
| `status` | yes | `done` \| `partial` \| `todo` \| `platform` \| `out-of-scope` |
| `weight` | yes | `1` (nice to have) … `5` (a server is not protectable without it) |
| `semantics` | yes | the sub-behaviours that must exist before the row can be `done` |
| `tests` | yes | test identifiers; **required** when `status = "done"` |
| `notes` | yes | what the row actually means, with the upstream quirk spelled out |

Command rows also carry `java` (the method name), `aliases`, `usage`,
`letter_flags` and `permission`. Flag rows also carry `flag_name`, `flag_type`,
`default` and `group_default`.

## Status

| Status | Score | Meaning |
|---|---:|---|
| `done` | 1.0 | implemented and covered by at least one named test |
| `partial` | 0.5 | implemented but missing documented sub-behaviours, or untested |
| `todo` | 0 | not implemented |
| `platform` | 0 | required, but delivered by a Sunrise mechanism rather than a port of the Java path. Counts only once it becomes `done` |
| `out-of-scope` | 0 | a documented refusal; the row exists so nobody re-opens the question by accident |

Weighted score = `Σ status_score × weight / Σ weight`.

## Editing rules

- A lane may edit `status`, `tests` and `notes` on the rows it owns.
- Ids, lanes, weights and the inventory are owned by the crate author: changing
  one is a coordinated commit, because the checker and the masterplan both key
  off them.
- A row is `done` only when its `tests` names a test that exists and fails when
  the implementation is removed.
