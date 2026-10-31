"""The voltage check's command line, the main module of a block's
`:<block>_<pdk>_voltages_report` action (ic/ledare/ledare.bzl):

    voltages report --circuit=<path> --pdk=gf180mcuD --block=<label>
        --generator=module:function [--spec=module:Class
        --parameters-file=<path> --requirements-file=<path>]
        [--simulation-manifest=<path> --simulation-results=<path> ...]
        --report=<path>

`report` reads the circuit that the block's layout action drew, and its
terminals' voltages at its DC states and over its activities' periods from
the electromigration check's pool,
`:<block>_<pdk>_electromigration_simulations`, which it plans none of, so
that the check simulates nothing of its own (given no pool, as tests and
scratch code run it, it simulates them itself), and writes its
VoltagesReport, binary, whether or not the block passes, without what the
target lists, as every program of a check that only reads the pool does
(pool.py's `main`): the report of `measure`, the check's function of what
it measures from, which a sweep calls too. Its test,
`:<block>_<pdk>_voltages`, is ic/ledare/layout/reading.py's `voltages`,
with voltages_reading.py's verdict, which this program doesn't contain.
"""

from __future__ import annotations

import sys
from collections.abc import Sequence

from ic.ledare.layout.electromigration.simulation import simulated_voltages, voltages
from ic.ledare.layout.signoff import pool, voltages_report_pb2
from ic.ledare.layout.signoff.voltages import measure_target


def measure(given: pool.Given) -> voltages_report_pb2.VoltagesReport:
    """The check's report of the block's voltages."""
    read = pool.reader(given.simulations, voltages, simulated_voltages)
    return measure_target(given.package.top, given.pdk, given.spec, given.target, read)


def main(argv: Sequence[str]) -> int:
    return pool.main(
        argv, "Checks the voltages across a block's devices' terminals.", measure
    )


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
