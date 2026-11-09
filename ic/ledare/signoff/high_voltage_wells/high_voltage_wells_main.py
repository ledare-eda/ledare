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
pool does (signoff/pool.py's `main`): the report of `measure`, the check's
function
of what it measures from, which a sweep calls too. Its test,
`:<block>_<pdk>_high_voltage_wells`, is ic/ledare/signoff/reading.py's
`high_voltage_wells`, with high_voltage_wells_reading.py's verdict, which
this program doesn't contain.
"""

from __future__ import annotations

import sys
from collections.abc import Sequence

from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.signoff import pool
from ic.ledare.signoff.electromigration.simulation import simulated_voltages, voltages
from ic.ledare.signoff.high_voltage_wells import high_voltage_wells_report_pb2
from ic.ledare.signoff.high_voltage_wells.high_voltage_wells import measure_target


def measure(given: pool.Given) -> high_voltage_wells_report_pb2.HighVoltageWellsReport:
    """The check's report of the block's wells' nets."""
    answer = signoff_lib.load(given.pdk).high_voltage_wells
    read = pool.reader(given.simulations, voltages, simulated_voltages)
    return measure_target(
        given.drawn(),
        given.package,
        given.pdk,
        answer,
        given.spec,
        given.target,
        read,
    )


def main(argv: Sequence[str]) -> int:
    return pool.main(
        argv,
        "Checks that the marker covers a block's high-voltage wells.",
        measure,
        reads_cells=True,
    )


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
