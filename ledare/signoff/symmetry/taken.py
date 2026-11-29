# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a block takes of Ledare's estimates of a mismatch that the units
of its groups of resistors and capacitors deal, as the symmetry check's
report and its pool's planner both read it (check.py, plan.py)."""

from __future__ import annotations

import argparse

from ledare.circuit import circuit_pb2
from ledare.pdk import estimate_part_pb2, mismatch_estimates
from ledare.pdk import estimates as estimates_lib
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.symmetry import mirror


def estimates(
    args: argparse.Namespace, pdk: pdk_lib.Pdk, package: circuit_pb2.Package
) -> tuple[list[estimate_part_pb2.EstimatePart], frozenset[str], dict[str, float]]:
    """Ledare's estimates of a mismatch that the units of a group of
    resistors or capacitors deal, loaded where `package` has such a group,
    and what the block takes of them: those that it declines
    (`--declined-estimate`) and its own figures (`--estimate-override`)."""
    declined = frozenset(args.declined_estimate)
    overrides: dict[str, float] = {}
    for argument in args.estimate_override:
        name, separator, value = argument.partition("|")
        if not separator or name in overrides:
            raise ValueError(
                f"--estimate-override={argument} isn't <estimate>|<value>, once"
            )
        overrides[name] = float(value)
    if not mirror.needs_units(package):
        return [], declined, overrides
    estimated = mismatch_estimates.load(pdk)
    estimates_lib.taken(estimated, declined, overrides)
    return estimated, declined, overrides
