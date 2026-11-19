"""Writes, for the runner's tests (ledare/spec/runner/report_tests.rs), what
runner.py's `record_chosen` records of gf180mcuD's mismatches of Ledare's
choosing from a plan, and what the runner's `record_chosen` records them
from: of each of three cases, the block under test's PDK and the records
that dut.py writes of its estimates (`chosen_mismatch`), with the Python's
records as its report's (`BlockUnderTest.report.chosen`), and the plan as
the runner's ids name its tests, without the prefix `test_` that the
Python's have. The cases: the estimate dealt by two tests' samples and the
MIM capacitor's added mismatch by one's; the estimate declined, and
overridden, where no sample has a unit of it.

    chosen_records <directory>

writes `block_<case>.binpb` and `plan_<case>.binpb` there, of each case, 0
to 2.
"""

from __future__ import annotations

import sys
from collections.abc import Sequence
from pathlib import Path
from types import SimpleNamespace
from typing import cast

from ledare.pdk import mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.spec import preparation_pb2, runner, spec_report_pb2
from ledare.spec import spec as spec_lib
from ledare.spec.dut import dut, dut_pb2

# The cell whose mismatch gf180mcuD's copy of the models adds.
_ADDED = "cap_mim_2f0fF"


def _plan(
    sessions: Sequence[tuple[str, list[str], list[str]]], prefix: str
) -> preparation_pb2.Preparation:
    """A plan of a session of each test of `sessions`, with the estimates and
    the added cells that it names, each id its test's name after `prefix`."""
    plan = preparation_pb2.Preparation()
    for test, estimates, added in sessions:
        plan.invocations.add(id=f"{prefix}{test}/0/samples/0").sessions.add(
            estimates=estimates, added=added
        )
    return plan


def main(argv: Sequence[str]) -> int:
    (directory,) = argv
    out = Path(directory)
    out.mkdir(parents=True, exist_ok=True)
    pdk = pdk_lib.load("gf180mcuD")
    estimated = mismatch_estimates.load(pdk)
    names = [estimate.name for estimate in estimated]
    spec = cast(spec_lib.Spec, SimpleNamespace(pdk=pdk))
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
        report = spec_report_pb2.SpecReport(pdk=pdk.name)
        runner.record_chosen(
            spec, report, _plan(sessions, "test_"), estimated, declined, overrides
        )
        block = dut_pb2.BlockUnderTest(
            pdk=pdk.descriptor,
            report=spec_report_pb2.SpecReport(chosen=report.chosen),
            mismatches=[
                dut.chosen_mismatch(estimate, declined, overrides)
                for estimate in sorted(estimated, key=lambda estimate: estimate.name)
            ],
        )
        (out / f"block_{case}.binpb").write_bytes(
            block.SerializeToString(deterministic=True)
        )
        (out / f"plan_{case}.binpb").write_bytes(
            _plan(sessions, "").SerializeToString(deterministic=True)
        )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
