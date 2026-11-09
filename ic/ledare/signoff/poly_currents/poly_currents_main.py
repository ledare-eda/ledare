"""The poly current check's command line, the main module of a block's
`:<block>_<pdk>_poly_currents_report` action (ic/ledare/ledare.bzl):

    poly_currents report --cells=<path> --circuit=<path> --pdk=<pdk>
        --block=<label> --generator=module:function [--spec=module:Class
        --parameters-file=<path> --requirements-file=<path>]
        [--simulation-manifest=<path> --simulation-results=<path> ...]
        --report=<path>

`report` reads the cells and the circuit that the block's layout action
drew, the PDK's answer to the hazard, `poly_currents`, from its sign-off
file (`signoff.load`), filled from Ledare's estimates of its figure that
the PDK leaves out, each from its library (`check_estimates.load`), and
the currents of its DC states from the
electromigration check's pool, `:<block>_<pdk>_electromigration_simulations`,
which it plans none of, so that the check simulates nothing of its own
(given no pool, as tests and scratch code run it, it simulates them
itself), and writes its PolyCurrentsReport, binary, whether or not the
block passes, without what the target lists, as every program of a check
that only reads the pool does (signoff/pool.py's `main`): the report of
`measure`,
the check's function of what it measures from, which a sweep calls too.
Its test, `:<block>_<pdk>_poly_currents`, is ic/ledare/signoff/reading.py's
`poly_currents`, with poly_currents_reading.py's verdict, which this
program doesn't contain. The guideline's program,
signoff/narrow_poly_main.py, is
this one's function given its hazard and Ledare's estimates of its figures
(`measuring`).
"""

from __future__ import annotations

import sys
from collections.abc import Callable, Sequence

from ic.ledare.pdk import check_estimates, estimates_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.pdk.poly_currents_estimates_listing import ESTIMATES
from ic.ledare.signoff import pool
from ic.ledare.signoff.electromigration.simulation import prepared, simulated
from ic.ledare.signoff.poly_currents import poly_currents_report_pb2
from ic.ledare.signoff.poly_currents.poly_currents import CURRENTS, measure_target

# Ledare's estimates of a check's figures that a program loads, of a PDK.
Estimated = Callable[[pdk_lib.Pdk], list[estimates_pb2.PdkEstimate]]


def estimated(pdk: pdk_lib.Pdk) -> list[estimates_pb2.PdkEstimate]:
    """Ledare's estimates of `poly_currents`' figure on `pdk`, each from its
    library."""
    return check_estimates.load(pdk, ESTIMATES, estimates_pb2.PdkEstimate)


def measuring(
    hazard: str, estimated: Estimated = estimated
) -> Callable[[pool.Given], poly_currents_report_pb2.PolyCurrentsReport]:
    """The check's function of what it measures from: the report of the
    block's runs of poly against the PDK's answer to `hazard`, a field of
    `Signoff` of a `PolyCurrents` answer, filled from `estimated`'s of the
    PDK (`check_estimates.filled`)."""

    def measure(given: pool.Given) -> poly_currents_report_pb2.PolyCurrentsReport:
        answers = check_estimates.filled(
            signoff_lib.load(given.pdk), estimated(given.pdk)
        )
        read = pool.reader(given.simulations, prepared, simulated)
        return measure_target(
            given.drawn(),
            given.package,
            given.pdk,
            hazard,
            answers,
            given.spec,
            given.target,
            read,
        )

    return measure


measure = measuring(CURRENTS)


def description(hazard: str) -> str:
    """What the program of `hazard`'s check says that it does."""
    return f"Checks the DC current in a block's runs of poly ({hazard})."


def main(argv: Sequence[str]) -> int:
    return pool.main(argv, description(CURRENTS), measure, reads_cells=True)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
