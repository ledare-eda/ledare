"""The hot carrier check's command line, the program of a block's
`:<block>_<pdk>_hot_carriers_report` action (ledare/ledare.bzl):

    hot_carriers report --circuit=<path> --pdk=gf180mcuD --block=<label>
        --readings=<path> --pool-answers=<path> --answers=<path>
        --report=<path>

`report` reads the circuit that the block's layout action drew, the PDK's
answer to the hazard, `hot_carriers`, filled from Ledare's estimates of
its figures that the PDK leaves out, as the PDK's answers file of the
check gives the catalogue (`--answers`, ledare/pdk/signoff_answers.py), and
as its readings give them (`--readings`, signoff/pool_readings.py), each
terminal's current and voltage at the block's DC states in the
electromigration check's pool, `:<block>_<pdk>_electromigration_simulations`,
and each MOSFET's channel current over its activities' periods in the
check's own, `:<block>_<pdk>_hot_carriers_simulations` (signoff/channels.py),
which a program of its own plans (hot_carriers_plan.py), so that the check
simulates nothing of its own, and writes its HotCarriersReport, binary,
whether or not the block passes, without what the target lists, as every
program of a check that only reads the pool does (signoff/pool.py's
`main`): the report of `measure`, the check's function of what it
measures from, which a sweep calls too. Its test,
`:<block>_<pdk>_hot_carriers`, is ledare/signoff/reading.py's
`hot_carriers`, with hot_carriers_reading.py's verdict, which this program
doesn't contain.
"""

from __future__ import annotations

import sys
from collections.abc import Sequence

from ledare.pdk import check_estimates, estimates_pb2, signoff_answers
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk.hot_carriers_estimates_listing import ESTIMATES
from ledare.signoff import pool
from ledare.signoff.hot_carriers import hot_carriers_report_pb2
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings
from ledare.signoff.hot_carriers.hot_carriers import measure_target


def estimated(pdk: pdk_lib.Pdk) -> list[estimates_pb2.PdkEstimate]:
    """Ledare's estimates of the hazard's figures on `pdk`, each from its
    library."""
    return check_estimates.load(pdk, ESTIMATES, estimates_pb2.PdkEstimate)


def measure(given: pool.Given) -> hot_carriers_report_pb2.HotCarriersReport:
    """The check's function of what it measures from: the report of the
    block's MOSFETs at their least lengths, against the PDK's answer filled
    from Ledare's estimates: as the PDK's answers file of the check keeps
    the catalogue (`given.answers`, ledare/pdk/signoff_answers.py), as its
    action reads it, or, where a sweep or a test gives none, filled here
    (`check_estimates.filled`)."""
    filled = (
        signoff_answers.read(given.answers)
        if given.answers is not None
        else check_estimates.filled(signoff_lib.load(given.pdk), estimated(given.pdk))
    )
    readings = given.readings
    if not isinstance(readings, ChannelReadings):
        raise ValueError(
            f"the hot carrier check of {given.target} reads its channels, which "
            "its readings don't give"
        )
    return measure_target(given.package, given.pdk, filled, readings, given.target)


def main(argv: Sequence[str]) -> int:
    return pool.main(
        argv,
        "Checks a block's MOSFETs at their least lengths for hot carriers.",
        measure,
        reads_answers=True,
        read=ChannelReadings.read,
    )


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
