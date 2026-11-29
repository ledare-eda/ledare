# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The planner of the symmetry check's pool, a program of its own apart
from the check's report (symmetry_report.rs), which ledare/spec/simulation.bzl's
`symmetry_simulations` runs at each stage of a block's pool
(proposals/layout_in_rust.md, step 16b):

    plan --extracted=<path> --circuit=<path> --pdk=gf180mcuD
         [--generator=module:function --spec=module:Class
         --parameters-file=<path> [--requirements-file=<path>]]
         [--declined-estimate=<estimate> ...]
         [--estimate-override=<estimate>|<value> ...]
         --simulation-plan-out=<path> --simulation-requests-out=<path> ...

It plans the calibration of the drops at the typical DC state that the
block's spec declares, and the passive units' simulations of a group of
resistors or capacitors, whose samples deal Ledare's estimates of a
mismatch as the block takes them (taken.py), from the extracted netlist
and the circuit (calibration.py), or, given `--out` in place of the
stages' files, writes the calibration's plan whole. It runs the check's
program, as a sweep runs it (symmetry_program.py), its comparisons thrown
away, to find which simulations they will ask for, request by request
(calibration.py's `plan`, proposals/layout_in_rust.md, Decided 16). The
planner names its files by their paths, as Bazel's actions do.
"""

from __future__ import annotations

import argparse
import os
import sys
from collections.abc import Sequence
from pathlib import Path

from ledare import arguments, block_spec
from ledare.circuit import circuit_pb2
from ledare.layout import extracted_marks
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.symmetry import calibration, mirror, taken
from ledare.spec import preparation, preparation_pb2


def plan(args: argparse.Namespace) -> bool:
    """Materialize currents and calibration requests before measuring them."""
    if os.environ.get("LEDARE_WORKERS", "1") != "1":
        raise ValueError("symmetry planning must use one CPU")
    pdk = pdk_lib.load(args.pdk)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    spice = Path(args.extracted).read_text()
    problem = extracted_marks.naming_error(spice)
    if problem is not None:
        raise ValueError(problem)
    instance = (
        block_spec.from_arguments(args, pdk, package, spec_first=True)
        if mirror.needs_operating_point(package)
        else None
    )
    estimated, declined, overrides = taken.estimates(args, pdk, package)
    if getattr(args, "simulation_plan_out", None):
        catalog = calibration.catalog(
            pdk,
            package,
            spice,
            instance,
            estimated=estimated,
            declined=declined,
            overrides=overrides,
        )
        previous = (
            preparation_pb2.Preparation.FromString(
                Path(args.simulation_previous).read_bytes()
            )
            if args.simulation_previous
            else None
        )
        planned = preparation.plan_stage(
            catalog,
            previous,
            preparation.Results(
                [Path(path) for path in args.simulation_results],
                [Path(path) for path in args.simulation_mismatch_results],
                previous.combined if previous is not None else (),
            ),
            Path(args.simulation_requests_out),
            args.simulation_stages,
        )
        if args.simulation_final and (
            any(not item.complete for item in planned.invocations)
            or any(Path(args.simulation_requests_out).iterdir())
        ):
            raise ValueError("symmetry calibration exceeded its allocated stages")
        Path(args.simulation_plan_out).write_bytes(
            planned.SerializeToString(deterministic=True)
        )
    else:
        planned = calibration.plan(
            pdk,
            package,
            spice,
            instance,
            estimated=estimated,
            declined=declined,
            overrides=overrides,
        )
        Path(args.out).write_bytes(planned.SerializeToString(deterministic=True))
    return True


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Plans the symmetry check's pool of simulations."
    )
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--extracted", required=True)
    parser.add_argument("--circuit", required=True)
    # The block's generator, spec, parameters and requirements, for the
    # typical DC state that its spec declares.
    parser.add_argument("--generator")
    parser.add_argument("--spec")
    parser.add_argument("--parameters-file")
    parser.add_argument("--requirements-file")
    parser.add_argument("--simulation-results", action="append", default=[])
    parser.add_argument("--simulation-mismatch-results", action="append", default=[])
    # What the block takes of Ledare's estimates of a mismatch, which the
    # units of its groups of resistors and capacitors deal.
    parser.add_argument("--declined-estimate", action="append", default=[])
    parser.add_argument("--estimate-override", action="append", default=[])
    parser.add_argument("--out")
    parser.add_argument("--input-paths", action="store_true")
    parser.add_argument("--simulation-plan-out")
    parser.add_argument("--simulation-requests-out")
    parser.add_argument("--simulation-previous")
    parser.add_argument("--simulation-stages", type=int, default=3)
    parser.add_argument("--simulation-final", action="store_true")
    return 0 if plan(arguments.parse(parser, argv)) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
