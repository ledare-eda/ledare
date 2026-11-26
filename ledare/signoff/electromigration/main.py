"""The electromigration check's command line, the program of a
block's `:<block>_<pdk>_electromigration_report` action (ledare/ledare.bzl):

    electromigration report --cells=<path> --circuit=<path>
        --pdk=gf180mcuD --block=<label> --generator=module:function
        [--spec=module:Class --parameters-file=<path>
        --requirements-file=<path>] --answers=<path>
        [--child=<field>|<target>|<module:function>|<path> ...]
        [--simulation-manifest=<path> --simulation-results=<path> ...]
        --report=<path>

`report` is the check's action, which reads the cells and the circuit that
the block's layout action drew, and its DC states' and activities'
currents from its pool of simulations, which a program of its own plans
from the circuit alone (plan.py; given no pool, as tests and scratch code
run it, it simulates them itself), and writes its ElectromigrationReport,
binary, whether or not the layout passes, without what the target lists.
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
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

from ledare import arguments, block_spec
from ledare import child as child_lib
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import from_library
from ledare.layout.tech import Tech
from ledare.pdk import descriptor_answers
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.check import measure_target
from ledare.signoff.electromigration.entering import Measured
from ledare.signoff.electromigration.simulation import (
    Limits,
    catalog,
    limited,
    prepared,
    simulated,
)
from ledare.spec import preparation, preparation_pb2
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec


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
    cell = from_library(library)
    spec = block_spec.from_arguments(args, pdk, package)

    def simulate(
        spec: Spec[Any, Any], conditions: Sequence[Condition]
    ) -> Mapping[At, Measured]:
        if not args.simulation_manifest:
            return simulated(spec, conditions)
        found = catalog(spec, conditions)
        planned = preparation_pb2.Preparation.FromString(
            Path(args.simulation_manifest).read_bytes()
        )
        results = preparation.Results(
            [Path(path) for path in args.simulation_results],
            [Path(path) for path in args.simulation_mismatch_results],
            planned.combined,
        )
        found.validate(planned, complete=True)
        return prepared(spec, found.bind(("bench", 0), planned, results))

    report = measure_target(
        cell,
        package,
        tech,
        spec,
        args.block,
        simulate,
        [child_lib.parse(argument) for argument in args.child],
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
    measuring.add_argument("--spec")
    measuring.add_argument("--pdk", required=True)
    measuring.add_argument("--generator", required=True)
    measuring.add_argument("--parameters-file")
    measuring.add_argument("--requirements-file")
    measuring.add_argument("--simulation-results", action="append", default=[])
    measuring.add_argument("--simulation-mismatch-results", action="append", default=[])
    # The PDK's electromigration limits filled from Ledare's estimates, as
    # the block takes those that the pool's planning reads: the check's own
    # answers file (ledare/pdk/answers.bzl).
    measuring.add_argument("--answers", required=True)
    measuring.add_argument(
        "--child",
        action="append",
        default=[],
        help="<field>|<target>|<module:function>|<parameters>",
    )
    measuring.add_argument("--simulation-manifest")
    measuring.add_argument("--report", required=True)
    args = arguments.parse(parser, argv)
    return 0 if run_report(args) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
