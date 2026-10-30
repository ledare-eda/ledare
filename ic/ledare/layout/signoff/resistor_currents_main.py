"""The resistor current check's command line, the main module of a block's
`:<block>_<pdk>_resistor_currents_report` action (ic/ledare/ledare.bzl):

    resistor_currents report --circuit=<path> --pdk=sky130A --block=<label>
        --generator=module:function [--spec=module:Class
        --parameters-file=<path> --requirements-file=<path>]
        [--simulation-manifest=<path> --simulation-results=<path> ...]
        --report=<path>

`report` reads the circuit that the block's layout action drew, the PDK's
answer to the hazard, from its sign-off file (`pdk.signoff`), and the
currents of its DC states and activities from the electromigration check's
pool, `:<block>_<pdk>_electromigration_simulations`, which it plans none
of, so that the check simulates nothing of its own (given no pool, as tests
and scratch code run it, it simulates them itself), and writes its
ResistorCurrentsReport, binary, whether or not the block passes, without
what the target lists. Its test, `:<block>_<pdk>_resistor_currents`, is
ic/ledare/layout/reading.py's `resistor_currents`, with
resistor_currents_reading.py's verdict, which this program doesn't
contain. The action names its files by their paths, as Bazel's actions do.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Mapping, Sequence
from typing import Any

from ic.ledare import arguments
from ic.ledare.layout.electromigration.entering import At, Measured
from ic.ledare.layout.electromigration.simulation import prepared, simulated
from ic.ledare.layout.signoff import pool
from ic.ledare.layout.signoff.resistor_currents import measure_target
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec


def run_report(args: argparse.Namespace) -> bool:
    """The check's action: measures the block's resistors' currents and
    writes its report."""
    pdk = pdk_lib.load(args.pdk)
    package = pool.circuit(args)
    spec = pool.spec_of(args, pdk, package)

    def read(
        spec: Spec[Any, Any], conditions: Sequence[Condition]
    ) -> Mapping[At, Measured]:
        benches = pool.bound(args, spec, conditions)
        if benches is None:
            return simulated(spec, conditions)
        return prepared(spec, benches)

    answer = pdk_lib.signoff(pdk).resistor_currents
    pool.write(args, measure_target(package.top, pdk, answer, spec, args.block, read))
    return True


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Checks the current per um of width of a block's resistors."
    )
    commands = parser.add_subparsers(dest="command", required=True)
    pool.add_arguments(commands.add_parser("report"))
    args = arguments.parse(parser, argv)
    return 0 if run_report(args) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
