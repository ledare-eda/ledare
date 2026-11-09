"""The diode bias check's command line, the main module of a block's
`:<block>_<pdk>_diode_bias_report` action (ic/ledare/ledare.bzl):

    diode_bias report --circuit=<path> --pdk=sky130A --block=<label>
        --generator=module:function [--spec=module:Class
        --parameters-file=<path> --requirements-file=<path>]
        [--simulation-manifest=<path> --simulation-results=<path> ...]
        --report=<path>

`report` reads the circuit that the block's layout action drew, the PDK's
answer to the hazard, from its sign-off file (`signoff.load`), and the
terminals' voltages of its DC states and over its activities' periods from
the electromigration check's pool,
`:<block>_<pdk>_electromigration_simulations`, which it plans none of, so
that the check simulates nothing of its own (given no pool, as tests and
scratch code run it, it simulates them itself), and writes its
DiodeBiasReport, binary, whether or not the block passes, without what
the target lists, as every program of a check that only reads the pool
does (signoff/pool.py's `main`): the report of `measure`, the check's
function of
what it measures from, which a sweep calls too. Its test,
`:<block>_<pdk>_diode_bias`, is ic/ledare/signoff/reading.py's
`diode_bias`, with diode_bias_reading.py's verdict, which this program
doesn't contain.
"""

from __future__ import annotations

import sys
from collections.abc import Sequence

from ic.ledare.pdk import check_estimates, estimate_part_pb2
from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.pdk.diode_bias_estimates_listing import ESTIMATES
from ic.ledare.signoff import pool
from ic.ledare.signoff.diode_bias import diode_bias_report_pb2
from ic.ledare.signoff.diode_bias.diode_bias import measure_target
from ic.ledare.signoff.electromigration.simulation import simulated_voltages, voltages


def measure(given: pool.Given) -> diode_bias_report_pb2.DiodeBiasReport:
    """The check's report of the block's diodes, by the voltage check's
    figures, the PDK's and Ledare's estimates of those that it leaves out,
    filled as the voltage check fills them
    (signoff/voltages/voltages_main.py)."""
    answer = signoff_lib.load(given.pdk).diode_bias
    read = pool.reader(given.simulations, voltages, simulated_voltages)
    estimated = check_estimates.load(
        given.pdk, ESTIMATES, estimate_part_pb2.EstimatePart
    )
    filled = check_estimates.filled(given.pdk.descriptor.signoff, estimated)
    return measure_target(
        given.package, given.pdk, answer, given.spec, given.target, read, filled
    )


def main(argv: Sequence[str]) -> int:
    return pool.main(argv, "Checks that a block's diodes are reverse-biased.", measure)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
