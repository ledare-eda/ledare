# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Renders a block's qualification table from its spec reports.

    bazel run //blocks/inverter:inverter_qualification_table
    bazel run //blocks/inverter:inverter_qualification_table -- --output=<path>

The table is the datasheet (ledare/spec/datasheet.py) of the reports that
the block's spec checks' actions wrote on each of its processes, before
layout and after it, which the binary depends on, so that what it reads is
of the block as it builds now: if a check can't run, or its simulations
fail, it fails to build, rather than read a report that an earlier build
left behind. `ledare_block` and `ledare_variant` make it for every target
with a spec. It is in no file of the source tree: `//ledare/tables:render`
writes every selected block's into a directory, as `<name>_qualification.md`
at its package (decisions/specs.md, "A block's qualification table is
rendered from its reports, ...").

Usage:

    qualification --target=<label> [--output=<path>]
                  [--unsimulated=<kind>|<why> ...]
                  [--estimates=<pdk>|<rlocation> ...]
                  <report's rlocation> ...

It prints the table, or writes it to `--output`, a path taken from the
directory that `bazel run` started in. `--target` is the binary's label,
which the table's first line names. `--unsimulated` names each kind of test
that the block's spec checks leave out, with why, from its BUILD.bazel
(`unsimulated`), which the reports don't say, as their actions get the kinds
alone; `--estimates` names, on each process, the block's extraction's file
of why it declines each of Ledare's estimates of a model's data that it
declines, and gives its own figure in place of others', from its
exceptions file (`estimate_decline`, `estimate_override`), as their actions
get the names and the figures alone. An argument `@<rlocation>` is a file
of arguments, one a line, as the binary and its launcher get the reasons
(`name_qualification_arguments`, ledare/arguments.py).
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Mapping, Sequence

from google.protobuf import text_format

from ledare import arguments
from ledare.signoff.reading_tests import arguments as listing_arguments
from ledare.spec import datasheet, reading, spec_report_pb2
from ledare.tables import table_file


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
    return f"<!-- Rendered by `bazel run {target}`. -->\n\n" + datasheet.render(
        found, unsimulated, reasons
    )


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", required=True)
    parser.add_argument("--output", default="")
    parser.add_argument("--unsimulated", action="append", default=[])
    parser.add_argument("--estimates", action="append", default=[])
    parser.add_argument("reports", nargs="+")
    args = arguments.parse(parser, argv)
    try:
        found = reading.read(args.reports)
        declined, overridden = listing_arguments.estimates(args.estimates)
        rendered = table(
            found,
            args.target,
            reading.unsimulated(args.unsimulated),
            {
                report.pdk: {
                    **declined.get(report.pdk, {}),
                    **overridden.get(report.pdk, {}),
                }
                for report in found
            },
        )
        table_file.write(rendered, args.output)
    except (OSError, ValueError, text_format.ParseError) as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
