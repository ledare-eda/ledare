# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The planner of the hot carrier check's pool of channels, a program of
its own apart from the check's report (hot_carriers_main.py), which
ledare/spec/simulation.bzl's `channel_simulations` runs at each stage of a
block's `:<block>_<pdk>_hot_carriers_simulations`
(proposals/layout_in_rust.md, step 16b):

    hot_carriers_plan --circuit=<path> --pdk=gf180mcuD --block=<label>
        --generator=module:function [--spec=module:Class
        --requirements-file=<path>] --parameters-file=<path>
        --pool-answers=<path>
        --simulation-plan-out=<path> --simulation-requests-out=<path> ...

It plans each activity's transient at each condition of the
electromigration check's pool, as that check's planner plans its own
(ledare/signoff/electromigration/plan.py), finding the use's temperature
covered by the PDK's electromigration limits as the pool's programs'
answers file gives them (`--pool-answers`, ledare/pdk/answers.bzl). It
holds none of the report's measuring. The planner names its files by their
paths, as Bazel's actions do.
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
from ledare.signoff import channels
from ledare.signoff.electromigration.limits import limited
from ledare.signoff.electromigration.simulation import conditions_of
from ledare.spec import preparation, preparation_pb2
from ledare.spec.conditions import Condition


def main(argv: Sequence[str]) -> int:
    """Plans the pool of channels: each activity's transient at each
    condition of the electromigration check's pool, or none where the
    check simulates nothing (a block without an activity) or fails before
    simulating (a use without a lifetime, or that the limits don't cover),
    which the report says."""
    if os.environ.get("LEDARE_WORKERS", "1") != "1":
        raise ValueError("the hot carrier check's planning must use one CPU")
    parser = argparse.ArgumentParser(description="Plans the channels' pool.")
    parser.add_argument("--input-paths", action="store_true")
    for flag in ("--pdk", "--block", "--generator", "--circuit", "--parameters-file"):
        parser.add_argument(flag, required=True)
    for flag in ("--spec", "--requirements-file", "--simulation-previous"):
        parser.add_argument(flag)
    # The PDK's answers file of the pool's programs (ledare/pdk/answers.bzl).
    parser.add_argument("--pool-answers", required=True)
    parser.add_argument("--simulation-plan-out", required=True)
    parser.add_argument("--simulation-requests-out", required=True)
    parser.add_argument("--simulation-stages", type=int, default=1)
    parser.add_argument("--simulation-final", action="store_true")
    parser.add_argument("--simulation-results", action="append", default=[])
    parser.add_argument("--simulation-mismatch-results", action="append", default=[])
    args = arguments.parse(parser, argv)
    pdk = pdk_lib.load(args.pdk)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    spec = block_spec.from_arguments(args, pdk, package)
    conditions: list[Condition] = []
    if spec is not None:
        try:
            limits = limited(pdk, descriptor_answers.read(Path(args.pool_answers)))
            conditions = conditions_of(spec, Tech(limits.pdk), args.block)
        except ValueError:
            # The report says it, as the electromigration check's does.
            conditions = []
    found = channels.catalog(spec, conditions)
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
        raise ValueError("the activities' channels exceeded their allocated stages")
    Path(args.simulation_plan_out).write_bytes(
        planned.SerializeToString(deterministic=True)
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
