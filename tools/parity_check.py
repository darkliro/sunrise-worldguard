#!/usr/bin/env python3
"""Validate the sunrise-worldguard parity ledger and print a coverage dashboard.

The ledger is the single source of truth for what "WorldGuard parity" means
here: one ``[[row]]`` per upstream command, flag or domain area. This script
checks the schema and the paperwork rules, then scores the rows.

    python3 tools/parity_check.py            # dashboard + validation
    python3 tools/parity_check.py --quiet    # exit status only

Exit status is non-zero for a malformed row, a duplicate id, an unknown lane,
a ``done`` row without a test, or an inventory that no longer matches the
oracle counts (45 command methods, 103 flags, 43 domain rows). The counts are
regenerated from the upstream clone with ``tools/gen_ledger.py``; if upstream
moves, update the oracles in this file in the same commit as the ledger.
"""

from __future__ import annotations

import argparse
import sys
import tomllib
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LEDGER = ROOT / "PARITY_LEDGER.toml"

REQUIRED = ("id", "kind", "family", "upstream", "lane", "status", "weight", "semantics", "tests", "notes")
KINDS = ("command", "flag", "domain")
STATUSES = {"done": 1.0, "partial": 0.5, "platform": 0.0, "todo": 0.0, "out-of-scope": 0.0}
EXPECTED = {"command": 45, "flag": 103, "domain": 43}

LANES = {
    "W1-A": "flag type system and the 103-row registry",
    "W1-B": "region shapes, containment, overlap",
    "W1-C": "ordering, domains, association",
    "W1-D": "index core and spatial index",
    "W1-E": "config surface",
    "W1-F": "native store and regions.yml import/export",
    "W2-A": "flag resolution engine",
    "W2-B": "query surface and cache",
    "W2-C": "region manager lifecycle",
    "W2-D": "session engine and handlers",
    "W2-E": "permission model",
    "W3-A": "region lifecycle commands",
    "W3-B": "inspection commands",
    "W3-C": "flag command",
    "W3-D": "hierarchy, membership and bypass commands",
    "W3-E": "admin commands",
    "W3-F": "general and debug commands",
    "W4-A": "attribution and block protection",
    "W4-B": "entity and player-state protection",
    "W4-C": "environment protection",
    "W4-D": "platform integrations",
    "W4-E": "chat and command protection",
    "W5-A": "storage migrations and refusals",
    "W5-B": "blacklist and chest protection",
    "W5-D": "player and operator documentation",
}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--quiet", action="store_true")
    args = parser.parse_args()

    errors: list[str] = []
    warnings: list[str] = []

    try:
        data = tomllib.loads(LEDGER.read_text())
    except FileNotFoundError:
        print(f"missing ledger: {LEDGER}", file=sys.stderr)
        return 2
    except tomllib.TOMLDecodeError as exc:
        print(f"malformed TOML: {exc}", file=sys.stderr)
        return 2

    rows = data.get("row", [])
    if not isinstance(rows, list) or not rows:
        print("ledger has no [[row]] tables", file=sys.stderr)
        return 2

    seen: set[str] = set()
    by_kind: Counter[str] = Counter()
    by_status: Counter[str] = Counter()
    by_lane: defaultdict[str, list[dict]] = defaultdict(list)
    weight_all = 0
    weight_done = 0.0

    for index, row in enumerate(rows, start=1):
        where = f"row #{index}"
        if not isinstance(row, dict):
            errors.append(f"{where}: not a table")
            continue
        missing = [key for key in REQUIRED if key not in row]
        if missing:
            errors.append(f"{where} ({row.get('id', '?')}): missing {', '.join(missing)}")
            continue
        row_id = row["id"]
        where = f"{row_id}"
        if not isinstance(row_id, str) or not row_id:
            errors.append(f"{where}: id must be a non-empty string")
        elif row_id in seen:
            errors.append(f"{where}: duplicate id")
        seen.add(row_id)

        if row["kind"] not in KINDS:
            errors.append(f"{where}: kind {row['kind']!r} is not one of {KINDS}")
        if row["status"] not in STATUSES:
            errors.append(f"{where}: status {row['status']!r} is not one of {tuple(STATUSES)}")
        if row["lane"] not in LANES:
            errors.append(f"{where}: lane {row['lane']!r} is not declared in the masterplan")
        weight = row["weight"]
        if not isinstance(weight, int) or isinstance(weight, bool) or not 1 <= weight <= 5:
            errors.append(f"{where}: weight must be an integer 1..=5")
            weight = 0
        if not isinstance(row["semantics"], list) or not row["semantics"]:
            errors.append(f"{where}: semantics must be a non-empty list")
        if not isinstance(row["tests"], list):
            errors.append(f"{where}: tests must be a list")
        if row["status"] == "done" and not row["tests"]:
            errors.append(f"{where}: status=done with no test reference")
        if row["status"] in ("platform", "out-of-scope") and "sunrise" not in row["notes"].lower() and "upstream" not in row["notes"].lower():
            warnings.append(f"{where}: {row['status']} row should say what replaces or refuses it")
        if not isinstance(row["notes"], str) or not row["notes"].strip():
            errors.append(f"{where}: notes must explain the row")

        by_kind[row["kind"]] += 1
        by_status[row["status"]] += 1
        by_lane[row["lane"]].append(row)
        weight_all += weight
        weight_done += STATUSES[row["status"]] * weight

    for kind, expected in EXPECTED.items():
        got = by_kind[kind]
        if got != expected:
            errors.append(f"inventory drift: {got} {kind} rows, expected {expected}")

    score = (weight_done / weight_all * 100) if weight_all else 0.0
    raw_done = sum(1 for row in rows if row["status"] == "done") / len(rows) * 100 if rows else 0.0

    if not args.quiet:
        print(f"ledger: {LEDGER.relative_to(ROOT)}")
        print(f"rows:   {len(rows)}  ({', '.join(f'{k}={by_kind[k]}' for k in KINDS)})")
        print(f"status: {', '.join(f'{k}={by_status[k]}' for k in STATUSES if by_status[k])}")
        print(f"score:  {score:.1f}% weighted, {raw_done:.1f}% raw")
        print()
        print(f"{'lane':6s} {'rows':>4s} {'weight':>6s} {'done':>5s}  area")
        for lane in sorted(LANES):
            lane_rows = by_lane.get(lane, [])
            if not lane_rows:
                continue
            lane_weight = sum(r["weight"] for r in lane_rows)
            lane_done = sum(STATUSES[r["status"]] * r["weight"] for r in lane_rows) / lane_weight * 100
            print(f"{lane:6s} {len(lane_rows):4d} {lane_weight:6d} {lane_done:4.0f}%  {LANES[lane]}")
        empty = [lane for lane in LANES if lane not in by_lane]
        if empty:
            print(f"\nlanes with no rows: {', '.join(empty)}")
        if warnings:
            print(f"\n{len(warnings)} warning(s):")
            for warning in warnings:
                print(f"  warning: {warning}")

    if errors:
        print(f"\n{len(errors)} error(s):", file=sys.stderr)
        for error in errors:
            print(f"  error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
