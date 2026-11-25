"""The voltage check's command line, the program of a block's
`:<block>_<pdk>_voltages_report` action (ledare/ledare.bzl):

    voltages report --circuit=<path> --pdk=gf180mcuD --block=<label>
        --generator=module:function [--spec=module:Class
        --parameters-file=<path> --requirements-file=<path>]
        [--simulation-manifest=<path> --simulation-results=<path> ...]
        --pool-answers=<path> --answers=<path> --report=<path>

`report` reads the circuit that the block's layout action drew, and its
terminals' voltages at its DC states and over its activities' periods from
the electromigration check's pool,
`:<block>_<pdk>_electromigration_simulations`, which it plans none of, so
that the check simulates nothing of its own (given no pool, as tests and
scratch code run it, it simulates them itself), and writes its
VoltagesReport, binary, whether or not the block passes, without what the
target lists, as every program of a check that only reads the pool does
(signoff/pool.py's `main`): the report of `measure`, the check's function
of what
it measures from, which a sweep calls too. Its test,
`:<block>_<pdk>_voltages`, is ledare/signoff/reading.py's `voltages`,
with voltages_reading.py's verdict, which this program doesn't contain.
"""

from __future__ import annotations

import sys
from collections.abc import Sequence

from ledare.pdk.voltages_estimates_listing import ESTIMATES
from ledare.signoff import pool
from ledare.signoff.electromigration.simulation import simulated_voltages, voltages
from ledare.signoff.voltages import voltages_report_pb2
from ledare.signoff.voltages.voltages import measure_target


def measure(given: pool.Given) -> voltages_report_pb2.VoltagesReport:
    """The check's report of the block's voltages, by the PDK's figures and
    Ledare's estimates of those that it leaves out, the descriptor's
    answers filled from them (`pool.filled_descriptor`)."""
    read = pool.reader(given.simulations, voltages, simulated_voltages)
    filled = pool.filled_descriptor(given, ESTIMATES)
    return measure_target(
        given.package, given.pdk, given.spec, given.target, read, filled
    )


def main(argv: Sequence[str]) -> int:
    return pool.main(
        argv,
        "Checks the voltages across a block's devices' terminals.",
        measure,
        reads_answers=True,
    )


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
