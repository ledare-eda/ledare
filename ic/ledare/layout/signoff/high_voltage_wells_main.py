"""The high-voltage wells' check's command line, the main module of a
block's `:<block>_<pdk>_high_voltage_wells_report` action
(ic/ledare/ledare.bzl):

    high_voltage_wells report --cells=<path> --circuit=<path> --pdk=sky130A
        --block=<label> --generator=module:function [--spec=module:Class
        --parameters-file=<path> --requirements-file=<path>]
        [--simulation-manifest=<path> --simulation-results=<path> ...]
        --report=<path>

`report` reads the cells and the circuit that the block's layout action
drew, the PDK's answer to the hazard, from its sign-off file
(`pdk.signoff`), and the terminals' voltages of its DC states and over its
activities' periods from the electromigration check's pool, `:<block>_<pdk>_electromigration_simulations`,
which it plans none of, so that the check simulates nothing of its own
(given no pool, as tests and scratch code run it, it simulates them
itself), and writes its HighVoltageWellsReport, binary, whether or not the
block passes, without what the target lists. Its test,
`:<block>_<pdk>_high_voltage_wells`, is ic/ledare/layout/reading.py's
`high_voltage_wells`, with high_voltage_wells_reading.py's verdict, which
this program doesn't contain. The action names its files by their paths,
as Bazel's actions do.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from ic.ledare import arguments
from ic.ledare.layout import cell_pb2
from ic.ledare.layout.cell import from_library
from ic.ledare.layout.electromigration.simulation import (
    VoltageReadings,
    simulated_voltages,
    voltages,
)
from ic.ledare.layout.signoff import pool
from ic.ledare.layout.signoff.high_voltage_wells import measure_target
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec


def run_report(args: argparse.Namespace) -> bool:
    """The check's action: measures the block's wells' nets and writes its
    report."""
    pdk = pdk_lib.load(args.pdk)
    package = pool.circuit(args)
    library = cell_pb2.Library.FromString(Path(args.cells).read_bytes())
    if library.top != package.top:
        raise ValueError(
            f"{args.cells} has the cells of {library.top}, not of {package.top}"
        )
    spec = pool.spec_of(args, pdk, package)

    def read(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> VoltageReadings:
        benches = pool.bound(args, spec, conditions)
        if benches is None:
            return simulated_voltages(spec, conditions)
        return voltages(spec, benches)

    answer = pdk_lib.signoff(pdk).high_voltage_wells
    report = measure_target(
        from_library(library), package, pdk, answer, spec, args.block, read
    )
    pool.write(args, report)
    return True


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Checks that the marker covers a block's high-voltage wells."
    )
    commands = parser.add_subparsers(dest="command", required=True)
    measuring = commands.add_parser("report")
    measuring.add_argument("--cells", required=True)
    pool.add_arguments(measuring)
    args = arguments.parse(parser, argv)
    return 0 if run_report(args) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
