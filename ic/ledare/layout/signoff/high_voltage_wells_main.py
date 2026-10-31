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
(`signoff.load`), and the terminals' voltages of its DC states and over its
activities' periods from the electromigration check's pool,
`:<block>_<pdk>_electromigration_simulations`, which it plans none of, so
that the check simulates nothing of its own (given no pool, as tests and
scratch code run it, it simulates them itself), and writes its
HighVoltageWellsReport, binary, whether or not the block passes, without
what the target lists, as every program of a check that only reads the
pool does (pool.py's `main`). Its test, `:<block>_<pdk>_high_voltage_wells`, is
ic/ledare/layout/reading.py's `high_voltage_wells`, with
high_voltage_wells_reading.py's verdict, which this program doesn't
contain.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from typing import Any

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.electromigration.simulation import simulated_voltages, voltages
from ic.ledare.layout.signoff import high_voltage_wells_report_pb2, pool
from ic.ledare.layout.signoff.high_voltage_wells import measure_target
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.spec.spec import Spec


def measure(
    args: argparse.Namespace,
    pdk: pdk_lib.Pdk,
    package: circuit_pb2.Package,
    spec: Spec[Any, Any] | None,
) -> high_voltage_wells_report_pb2.HighVoltageWellsReport:
    """The check's report of the block's wells' nets."""
    answer = signoff_lib.load(pdk).high_voltage_wells
    read = pool.reader(args, voltages, simulated_voltages)
    cell = pool.cells(args, package)
    return measure_target(cell, package, pdk, answer, spec, args.block, read)


def main(argv: Sequence[str]) -> int:
    return pool.main(
        argv,
        "Checks that the marker covers a block's high-voltage wells.",
        measure,
        reads_cells=True,
    )


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
