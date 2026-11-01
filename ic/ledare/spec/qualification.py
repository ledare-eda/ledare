"""Checks a block's qualification table against its spec reports, or updates it.

    bazel test //ic/blocks/inverter:inverter_qualification_table_check
    bazel run //ic/blocks/inverter:inverter_qualification_table -- --update

The table is the datasheet (ic/ledare/spec/datasheet.py) of the reports that
the block's spec checks' actions wrote on each of its processes, before
layout and after it, which both targets depend on, so that what they read is
of the block as it builds now: if a check can't run, or its simulations
fail, they fail to build, rather than read a report that an earlier build
left behind. `ledare_block` makes them for a block that names its table
(`qualification_table`).

Usage:

    qualification --table=<rlocation> --source=<path in the workspace>
                  --target=<label> [--unsimulated=<kind>|<why> ...]
                  [--declined-estimate=<estimate>|<why> ...]
                  [--estimate-override=<pdk>|<estimate>|<why> ...]
                  <report's rlocation> ...
    qualification --update --source=<path in the workspace>
                  --target=<label> [...] <report's rlocation> ...

`--unsimulated` names each kind of test that the block's spec checks leave
out, with why, from its BUILD.bazel (`unsimulated`), which the reports
don't say, as their actions get the kinds alone; `--declined-estimate`
and `--estimate-override` say why it declines each of Ledare's estimates
that it declines, and gives its own figure in place of others', by PDK
(`declined_estimates`, `estimate_overrides`), as their actions get the
names and the figures alone.

The check, the test, reads `--table`, the committed table in the runfiles.
The update, the binary, from `bazel run`, writes `--source`, the table's path
in the workspace, without reading it, so that it writes a block's first
table as it writes any other: the binary doesn't have the table in its
runfiles, which a missing file would fail to build. `--target` is the
binary's label, which the table's first line names.
"""

from __future__ import annotations

import argparse
import difflib
import os
import sys
from collections.abc import Mapping, Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.ledare import listing
from ic.ledare.spec import datasheet, reading, spec_report_pb2


def table(
    found: Sequence[spec_report_pb2.SpecReport],
    target: str,
    unsimulated: Mapping[str, str] = {},
    reasons: Mapping[str, Mapping[str, str]] = {},
) -> str:
    """The table that `found`, a block's reports, give, as `target` writes
    it, of a block whose spec checks leave out what `unsimulated` names,
    and that declines or overrides Ledare's estimates for `reasons`, by
    PDK, then the estimate's name."""
    return datasheet.generated(
        datasheet.render(found, unsimulated, reasons),
        f"`bazel run {target} -- --update`",
    )


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--table")
    parser.add_argument("--source", required=True)
    parser.add_argument("--target", required=True)
    parser.add_argument("--update", action="store_true")
    parser.add_argument("--unsimulated", action="append", default=[])
    parser.add_argument("--declined-estimate", action="append", default=[])
    parser.add_argument("--estimate-override", action="append", default=[])
    parser.add_argument("reports", nargs="+")
    args = parser.parse_args(argv)
    if args.update and args.table:
        parser.error("--update writes the table without reading it: no --table")
    if not args.update and not args.table:
        parser.error(
            f"{args.target} writes the table: run it with `-- --update`; "
            f"`bazel test {args.target}_check` checks it"
        )
    try:
        found = reading.read(args.reports)
        declined = listing.declined(args.declined_estimate)
        overridden = listing.overridden(args.estimate_override)
        expected = table(
            found,
            args.target,
            reading.unsimulated(args.unsimulated),
            {
                report.pdk: {**declined, **overridden.get(report.pdk, {})}
                for report in found
            },
        )
        if args.update:
            root = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
            if root is None:
                raise ValueError(f"use bazel run {args.target} -- --update")
            (Path(root) / args.source).write_text(expected)
            return 0
        files = runfiles.Create()
        located = files.Rlocation(args.table) if files is not None else None
        committed = Path(located or args.table).read_text()
    except (OSError, ValueError, text_format.ParseError) as error:
        print(error, file=sys.stderr)
        return 1
    if committed == expected:
        return 0
    sys.stdout.writelines(
        difflib.unified_diff(
            committed.splitlines(keepends=True),
            expected.splitlines(keepends=True),
            args.source,
            "the reports' table",
        )
    )
    print(
        f"\n{args.source} isn't the table of the block's reports; "
        f"run `bazel run {args.target} -- --update`"
    )
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
