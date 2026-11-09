"""The resistor current check's command line, the main module of a block's
`:<block>_<pdk>_resistor_currents_report` action (ic/ledare/ledare.bzl):

    resistor_currents report --circuit=<path> --pdk=sky130A --block=<label>
        --generator=module:function [--spec=module:Class
        --parameters-file=<path> --requirements-file=<path>]
        [--simulation-manifest=<path> --simulation-results=<path> ...]
        --report=<path>

`report` reads the circuit that the block's layout action drew, the PDK's
answer to the hazard, `resistor_currents`, from its sign-off file
(`signoff.load`), and the currents of its DC states and activities from the
electromigration check's pool,
`:<block>_<pdk>_electromigration_simulations`, which it plans none of, so
that the check simulates nothing of its own (given no pool, as tests and
scratch code run it, it simulates them itself), and writes its
ResistorCurrentsReport, binary, whether or not the block passes, without
what the target lists, as every program of a check that only reads the
pool does (signoff/pool.py's `main`): the report of `measure`, the check's
function
of what it measures from, which a sweep calls too. Its test,
`:<block>_<pdk>_resistor_currents`, is ic/ledare/signoff/reading.py's
`resistor_currents`, with resistor_currents_reading.py's verdict, which
this program doesn't contain. The guideline's program,
preferred_resistor_currents_main.py, is this one, its function given its
hazard (`measuring`).
"""

from __future__ import annotations

import sys
from collections.abc import Callable, Sequence

from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.signoff import pool
from ic.ledare.signoff.electromigration.simulation import prepared, simulated
from ic.ledare.signoff.resistor_currents import resistor_currents_report_pb2
from ic.ledare.signoff.resistor_currents.resistor_currents import measure_target

# The hazard, its field of `Signoff`, which names the check in
# `known_violations` and `unchecked` too.
HAZARD = "resistor_currents"


def measuring(
    hazard: str,
) -> Callable[[pool.Given], resistor_currents_report_pb2.ResistorCurrentsReport]:
    """The check's function of what it measures from: the report of the
    block's resistors' currents against the PDK's answer to `hazard`, a
    field of `Signoff` of a `ResistorCurrents` answer."""

    def measure(
        given: pool.Given,
    ) -> resistor_currents_report_pb2.ResistorCurrentsReport:
        answer = getattr(signoff_lib.load(given.pdk), hazard)
        read = pool.reader(given.simulations, prepared, simulated)
        return measure_target(
            given.package,
            given.pdk,
            hazard,
            answer,
            given.spec,
            given.target,
            read,
        )

    return measure


measure = measuring(HAZARD)


def description(hazard: str) -> str:
    """What the program of `hazard`'s check says that it does."""
    return f"Checks the current per um of width of a block's resistors ({hazard})."


def main(argv: Sequence[str]) -> int:
    return pool.main(argv, description(HAZARD), measure)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
