"""The electromigration check's command line, the program of a
block's `:<block>_<pdk>_electromigration_report` action (ledare/ledare.bzl):

    electromigration report --cells=<path> --circuit=<path>
        --pdk=gf180mcuD --block=<label> --answers=<path> --readings=<path>
        --report=<path>

`report` is the check's action, which reads the cells and the circuit that
the block's layout action drew, and its DC states' and activities'
currents in its pool of simulations, which a program of its own plans from
the circuit alone (plan.py), as its readings give them, with what the
block's spec declares and its children's targets (`--readings`,
signoff/pool_readings.py), and writes its ElectromigrationReport, binary,
whether or not the layout passes, without what the target lists.
It holds the PDK's limits filled from Ledare's estimates as the check's
answers file gives them (`--answers`, ledare/pdk/answers.bzl), every one
of the limits, as the block takes those that the pool's planning reads,
a column above the PDK's hottest, as they change which temperatures the
limits cover, never their reasons, which its test reads with the rest of
what the block takes. Its
test,
`:<block>_<pdk>_electromigration`, is ledare/signoff/reading.py's
`electromigration`, with report.py's verdict, which this program doesn't
contain. The action names its files by their paths, as Bazel's actions
do.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from ledare import arguments
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import from_library
from ledare.layout.tech import Tech
from ledare.pdk import descriptor_answers
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.electromigration.check import measure_target
from ledare.signoff.electromigration.limits import Limits, limited
from ledare.signoff.readings import Readings


def limits(args: argparse.Namespace, pdk: pdk_lib.Pdk) -> Limits:
    """`pdk`'s electromigration limits filled from Ledare's estimates of
    them, as the answers file that the command names keeps them
    (ledare/pdk/descriptor_answers.py): those that the pool's planning
    reads, as the block takes them, and the check's figures alone too, as
    the action measures against every one of them, whatever the block
    takes, which its test reads."""
    return limited(pdk, descriptor_answers.read(Path(args.answers)))


def run_report(args: argparse.Namespace) -> bool:
    """The check's action: measures the layout and writes its report."""
    pdk = pdk_lib.load(args.pdk)
    filled = limits(args, pdk)
    tech = Tech(filled.pdk)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    library = cell_pb2.Library.FromString(Path(args.cells).read_bytes())
    if library.top != package.top:
        raise ValueError(
            f"{args.cells} has the cells of {library.top}, not of {package.top}"
        )
    report = measure_target(
        from_library(library),
        package,
        tech,
        Readings.read(Path(args.readings)),
        args.block,
        filled,
    )
    Path(args.report).write_bytes(report.SerializeToString(deterministic=True))
    return True


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Checks the current in a block's wires and cuts."
    )
    commands = parser.add_subparsers(dest="command", required=True)
    measuring = commands.add_parser("report")
    measuring.add_argument("--cells", required=True)
    # The target, as errors name it.
    measuring.add_argument("--block", required=True)
    measuring.add_argument("--circuit", required=True)
    measuring.add_argument("--pdk", required=True)
    # The PDK's electromigration limits filled from Ledare's estimates, as
    # the block takes those that the pool's planning reads: the check's own
    # answers file (ledare/pdk/answers.bzl).
    measuring.add_argument("--answers", required=True)
    # What the check reads of the block's spec and its pool
    # (signoff/pool_readings.py).
    measuring.add_argument("--readings", required=True)
    measuring.add_argument("--report", required=True)
    args = arguments.parse(parser, argv)
    return 0 if run_report(args) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
