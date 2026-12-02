# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a sweep's variants take of Ledare's estimates (`ledare_sweep`'s
`exceptions`): its block's, which they inherit, each estimate that the
sweep's own file declines or overrides in place of the block's, its reason
naming the sweep.

It reads the block's extraction's files on the sweep's process and the
sweep's own extraction's, of each kind of estimate without reasons
(`TakenEstimates`, which the simulations read) and of each reader with them
(`EstimateReasons`), and writes one of each, as a target's extraction writes
them: sorted by the estimate's name, so that their bytes are a function of
what they hold. The sweep's file states its declines and overrides alone,
which it refuses otherwise, naming the sweep, as a sweep's variant lists
no shortfalls of its own.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format

from ledare import arguments, exceptions_pb2

# The entries of an exceptions file that a sweep's may hold.
_ESTIMATE_ENTRIES = ("estimate_decline", "estimate_override")


def _read(path: str) -> exceptions_pb2.TakenEstimates:
    """The TakenEstimates of the file at `path`."""
    return exceptions_pb2.TakenEstimates.FromString(Path(path).read_bytes())


def taken(
    block: exceptions_pb2.TakenEstimates, swept: exceptions_pb2.TakenEstimates
) -> exceptions_pb2.TakenEstimates:
    """What the variants take of one kind of estimate: the block's, but for
    each estimate that the sweep declines or overrides, the sweep's."""
    own = set(swept.declined) | {found.estimate for found in swept.overridden}
    merged = exceptions_pb2.TakenEstimates()
    merged.declined.extend(
        sorted({*(name for name in block.declined if name not in own), *swept.declined})
    )
    overridden = [found for found in block.overridden if found.estimate not in own]
    merged.overridden.extend(
        sorted([*overridden, *swept.overridden], key=lambda found: found.estimate)
    )
    return merged


def reasons(
    block: exceptions_pb2.EstimateReasons,
    swept: exceptions_pb2.EstimateReasons,
    sweep: str,
) -> exceptions_pb2.EstimateReasons:
    """What the variants take of the estimates that one reader reads, with
    why: the block's, but for each estimate that the sweep declines or
    overrides, the sweep's, whose reason names the sweep."""
    own = {found.estimate for found in swept.declined} | {
        found.estimate for found in swept.overridden
    }
    merged = exceptions_pb2.EstimateReasons()
    declined = [found for found in block.declined if found.estimate not in own]
    overridden = [found for found in block.overridden if found.estimate not in own]
    for found in swept.declined:
        declined.append(
            exceptions_pb2.ExtractedEstimateDecline(
                estimate=found.estimate, why=f"the sweep {sweep}: {found.why}"
            )
        )
    for found in swept.overridden:
        named = exceptions_pb2.ExtractedEstimateOverride()
        named.CopyFrom(found)
        named.why = f"the sweep {sweep}: {found.why}"
        overridden.append(named)
    merged.declined.extend(sorted(declined, key=lambda found: found.estimate))
    merged.overridden.extend(sorted(overridden, key=lambda found: found.estimate))
    return merged


def file_problem(path: Path, sweep: str) -> str | None:
    """Why the sweep's exceptions file can't be a sweep's, or None: an entry
    other than an estimate's decline or override, which no sweep's variant
    takes, as it lists no shortfalls of its own."""
    found = text_format.Parse(path.read_text(), exceptions_pb2.Exceptions())
    others = sorted(
        field.name
        for field, _ in found.ListFields()
        if field.name not in ("target", *_ESTIMATE_ENTRIES)
    )
    if others:
        return (
            f"{sweep}: its exceptions file, {path}, has {', '.join(others)}, but a "
            "sweep's states what its variants take of Ledare's estimates alone, "
            "`estimate_decline` and `estimate_override`: a sweep's variant lists "
            "no shortfalls of its own"
        )
    return None


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sweep", required=True, help="the sweep's label")
    parser.add_argument(
        "--exceptions", required=True, help="the sweep's exceptions file"
    )
    parser.add_argument(
        "--estimates",
        action="append",
        default=[],
        help="kind|block's file|sweep's file|out, each kind's TakenEstimates",
    )
    parser.add_argument(
        "--reasons",
        action="append",
        default=[],
        help="reader|block's file or empty|sweep's file|out, each reader's EstimateReasons",
    )
    args = arguments.parse(parser, argv)
    problem = file_problem(Path(args.exceptions), args.sweep)
    if problem:
        print(problem, file=sys.stderr)
        return 1
    for found in args.estimates:
        _, block, swept, out = found.split("|")
        merged = taken(_read(block), _read(swept))
        Path(out).write_bytes(merged.SerializeToString(deterministic=True))
    for found in args.reasons:
        _, block, swept, out = found.split("|")
        block_reasons = exceptions_pb2.EstimateReasons()
        if block:
            block_reasons.ParseFromString(Path(block).read_bytes())
        swept_reasons = exceptions_pb2.EstimateReasons.FromString(
            Path(swept).read_bytes()
        )
        merged_reasons = reasons(block_reasons, swept_reasons, args.sweep)
        Path(out).write_bytes(merged_reasons.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
