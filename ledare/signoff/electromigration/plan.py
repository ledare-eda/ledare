# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The planner of the electromigration check's pool, a program of its own
apart from the check's report (main.py), which ledare/spec/simulation.bzl's
`electromigration_simulations` runs at each stage of a block's pool
(proposals/layout_in_rust.md, step 16b):

    plan --circuit=<path> --pdk=gf180mcuD --block=<label>
        --generator=module:function [--spec=module:Class
        --requirements-file=<path>] --parameters-file=<path>
        --answers=<path> --simulation-plan-out=<path>
        --simulation-requests-out=<path> [--simulation-previous=<path>
        --simulation-results=<path> ...] [--simulation-final]

It plans the simulations of the block's DC states and activities at the
conditions of its use, from the circuit that the layout action drew and
the use alone, not the drawn cells, which it doesn't read, with the PDK's
electromigration limits filled from Ledare's estimates as the pool's
programs' answers file gives them (`--answers`, ledare/pdk/answers.bzl),
by which it finds the use's temperature covered. It holds none of the
report's measuring, so that the report's program can move to Rust while
the planning stays Python (Decided 16). The planner names its files by
their paths, as Bazel's actions do.
"""

from __future__ import annotations

import argparse
import os
import sys
from collections.abc import Sequence
from pathlib import Path

from ledare import arguments, block_spec
from ledare.circuit import circuit_pb2
from ledare.layout.tech import Tech
from ledare.pdk import descriptor_answers
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.electromigration.limits import limited
from ledare.signoff.electromigration.simulation import catalog, conditions_of
from ledare.spec import preparation, preparation_pb2
from ledare.spec.conditions import Condition


def plan(args: argparse.Namespace) -> None:
    """Plans the pool's simulations of the DC states and the activities, or
    none where the check simulates nothing (a block without either) or
    fails before simulating (a PDK without limits, a use without a
    lifetime), which the report's test reports. The currents depend on the
    circuit and the use, not on the drawn cells, which it doesn't read."""
    if os.environ.get("LEDARE_WORKERS", "1") != "1":
        raise ValueError("electromigration planning must use one CPU")
    pdk = pdk_lib.load(args.pdk)
    tech = Tech(limited(pdk, descriptor_answers.read(Path(args.answers))).pdk)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    spec = block_spec.from_arguments(args, pdk, package)
    conditions: list[Condition] = []
    if spec is not None:
        try:
            conditions = conditions_of(spec, tech, args.block)
        except ValueError:
            # The report's test says it: ElectromigrationError,
            # RequirementError or TechError.
            conditions = []
    found = catalog(spec, conditions)
    previous = (
        preparation_pb2.Preparation.FromString(
            Path(args.simulation_previous).read_bytes()
        )
        if args.simulation_previous
        else None
    )
    planned = preparation.plan_stage(
        found,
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
        raise ValueError(
            "the DC states' and the activities' currents exceeded their "
            "allocated stages"
        )
    Path(args.simulation_plan_out).write_bytes(
        planned.SerializeToString(deterministic=True)
    )


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Plans the electromigration check's pool of simulations."
    )
    # The target, as errors name it.
    parser.add_argument("--block", required=True)
    parser.add_argument("--circuit", required=True)
    parser.add_argument("--spec")
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--generator", required=True)
    parser.add_argument("--parameters-file")
    parser.add_argument("--requirements-file")
    # The PDK's electromigration limits filled from Ledare's estimates
    # that the pool's planning reads, as the block takes them: the pool's
    # programs' answers file (ledare/pdk/answers.bzl).
    parser.add_argument("--answers", required=True)
    parser.add_argument("--input-paths", action="store_true")
    parser.add_argument("--simulation-plan-out", required=True)
    parser.add_argument("--simulation-requests-out", required=True)
    parser.add_argument("--simulation-previous")
    parser.add_argument("--simulation-stages", type=int, default=2)
    parser.add_argument("--simulation-final", action="store_true")
    parser.add_argument("--simulation-results", action="append", default=[])
    parser.add_argument("--simulation-mismatch-results", action="append", default=[])
    plan(arguments.parse(parser, argv))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
