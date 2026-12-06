# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes, for the runner's tests (ledare/spec/runner/report_tests.rs),
what the runner records gf180mcuD's mismatches of Ledare's choosing from:
of each of three cases, the block under test's PDK and the records that
dut.py writes of its estimates (`chosen_mismatch`), and the plan as the
runner's ids name its tests, with the stage's index of its simulations,
whose estimates and added cells the compile program finds. The cases: the
estimate dealt by two tests' samples and the MIM capacitor's added mismatch
by one's; the estimate declined, and overridden, where no sample has a unit
of it. The tests hold the runner's records of them to theirs, written down
when the Python check went.

    chosen_records <directory>

writes `block_<case>.binpb`, `plan_<case>.binpb` and `compiled_<case>.binpb`
there, of each case, 0 to 2.
"""

from __future__ import annotations

import sys
from collections.abc import Sequence
from pathlib import Path

from ledare.pdk import mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.sim import index_pb2
from ledare.spec import preparation_pb2
from ledare.spec.dut import dut, dut_pb2

# The cell whose mismatch gf180mcuD's copy of the models adds.
_ADDED = "cap_mim_2f0fF"


def _plan(
    sessions: Sequence[tuple[str, list[str], list[str]]],
) -> tuple[preparation_pb2.Preparation, index_pb2.Compiled]:
    """A plan of a simulation of each test of `sessions`, each id its test's
    name, and the stage's index, of each simulation the estimates and the
    added cells that it names."""
    plan = preparation_pb2.Preparation()
    compiled = index_pb2.Compiled()
    for position, (test, estimates, added) in enumerate(sessions):
        plan.invocations.add(id=f"{test}/0/samples/0").history.add(
            stage=0, simulations=[position]
        )
        compiled.simulations.add(estimates=estimates, added=added)
    return plan, compiled


def main(argv: Sequence[str]) -> int:
    (directory,) = argv
    out = Path(directory)
    out.mkdir(parents=True, exist_ok=True)
    pdk = pdk_testing.load("gf180mcuD")
    estimated = mismatch_estimates.load(pdk)
    names = [estimate.name for estimate in estimated]
    dealt = [("mismatch", names, [_ADDED]), ("matching", names, [])]
    cases: list[
        tuple[
            Sequence[tuple[str, list[str], list[str]]], frozenset[str], dict[str, float]
        ]
    ] = [
        (dealt, frozenset(), {}),
        ([], frozenset(names), {}),
        ([], frozenset(), {name: 2.5 for name in names}),
    ]
    for case, (sessions, declined, overrides) in enumerate(cases):
        block = dut_pb2.BlockUnderTest(
            pdk=pdk.descriptor,
            facts=pdk_lib.simulator_facts_of(pdk),
            mismatches=[
                dut.chosen_mismatch(estimate, declined, overrides)
                for estimate in sorted(estimated, key=lambda estimate: estimate.name)
            ],
        )
        (out / f"block_{case}.binpb").write_bytes(
            block.SerializeToString(deterministic=True)
        )
        plan, compiled = _plan(sessions)
        (out / f"plan_{case}.binpb").write_bytes(
            plan.SerializeToString(deterministic=True)
        )
        (out / f"compiled_{case}.binpb").write_bytes(
            compiled.SerializeToString(deterministic=True)
        )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
