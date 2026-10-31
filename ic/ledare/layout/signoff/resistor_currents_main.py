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
pool does (pool.py's `main`). Its test, `:<block>_<pdk>_resistor_currents`,
is ic/ledare/layout/reading.py's `resistor_currents`, with
resistor_currents_reading.py's verdict, which this program doesn't
contain. The guideline's program, preferred_resistor_currents_main.py, is
this one, given its hazard (`main`'s `hazard`).
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Callable, Sequence
from typing import Any

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.electromigration.simulation import prepared, simulated
from ic.ledare.layout.signoff import pool, resistor_currents_report_pb2
from ic.ledare.layout.signoff.resistor_currents import measure_target
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.spec.spec import Spec

_Measure = Callable[
    [argparse.Namespace, pdk_lib.Pdk, circuit_pb2.Package, Spec[Any, Any] | None],
    resistor_currents_report_pb2.ResistorCurrentsReport,
]


def measuring(hazard: str) -> _Measure:
    """The report of the block's resistors' currents against the PDK's
    answer to `hazard`, a field of `Signoff` of a `ResistorCurrents`
    answer."""

    def measure(
        args: argparse.Namespace,
        pdk: pdk_lib.Pdk,
        package: circuit_pb2.Package,
        spec: Spec[Any, Any] | None,
    ) -> resistor_currents_report_pb2.ResistorCurrentsReport:
        answer = getattr(signoff_lib.load(pdk), hazard)
        read = pool.reader(args, prepared, simulated)
        return measure_target(package.top, pdk, hazard, answer, spec, args.block, read)

    return measure


def main(argv: Sequence[str], hazard: str = "resistor_currents") -> int:
    """The program of `hazard`'s check: `resistor_currents`, or, from
    preferred_resistor_currents_main.py, the guideline beside it."""
    return pool.main(
        argv,
        f"Checks the current per um of width of a block's resistors ({hazard}).",
        measuring(hazard),
    )


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
