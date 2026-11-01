"""Tests of what a spec check's report says of Ledare's estimates that the
block declines or gives its own figure for: what the runner records of
them from a plan (`runner.record_chosen`), and what the spec test refuses
of that (`reading.estimate_problems`)."""

from __future__ import annotations

import unittest
from types import SimpleNamespace
from typing import cast

from ic.ledare.pdk import mismatch_estimates
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.spec import preparation_pb2, reading, runner, spec_report_pb2
from ic.ledare.spec import spec as spec_lib

_NAME = "estimated_resistor_mismatch"


def _plan(*tests: str) -> preparation_pb2.Preparation:
    """A plan whose sessions of `tests` have the estimate's units."""
    plan = preparation_pb2.Preparation()
    for test in tests:
        plan.invocations.add(id=f"{test}/0/0").sessions.add(estimates=[_NAME])
    return plan


class ChosenTest(unittest.TestCase):
    def setUp(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        self.estimated = mismatch_estimates.load(pdk)
        self.spec = cast(spec_lib.Spec, SimpleNamespace(pdk=pdk))

    def recorded(
        self,
        plan: preparation_pb2.Preparation,
        declined: frozenset[str] = frozenset(),
        overrides: dict[str, float] = {},
    ) -> spec_report_pb2.SpecReport:
        report = spec_report_pb2.SpecReport(pdk="gf180mcuD")
        runner.record_chosen(
            self.spec, report, plan, self.estimated, declined, overrides
        )
        return report

    def test_records_what_the_block_takes_with_the_tests(self) -> None:
        """Dealt by Ledare's figure, by the block's own, or declined, an
        estimate is recorded with the tests whose samples have its cell,
        and the spec test refuses none of them."""
        plan = _plan("test_b", "test_a")
        for declined, overrides in [
            (frozenset(), {}),
            (frozenset({_NAME}), {}),
            (frozenset(), {_NAME: 2.5}),
        ]:
            report = self.recorded(plan, declined, overrides)
            (chosen,) = report.chosen
            self.assertEqual(list(chosen.tests), ["test_a", "test_b"])
            self.assertEqual(chosen.declined, bool(declined))
            self.assertEqual(chosen.own_percent_um, overrides.get(_NAME, 0.0))
            self.assertEqual(chosen.coefficient_percent_um, 3.47)
            self.assertEqual(reading.estimate_problems(report), [])

    def test_records_and_refuses_one_that_nothing_rests_on(self) -> None:
        """Without a sample of its cell, an estimate is recorded only where
        the block declines or overrides it, so that the spec test refuses
        that; and an override that is the estimate's own figure is refused
        too."""
        self.assertEqual(list(self.recorded(_plan()).chosen), [])
        declined = self.recorded(_plan(), frozenset({_NAME}))
        self.assertEqual(
            reading.estimate_problems(declined),
            [
                "declined_estimates lists estimated_resistor_mismatch, but nothing "
                "in the block rests on it on gf180mcuD: no Monte Carlo test's "
                "samples have a unit of `poly_high` (ppolyf_u_1k); remove it"
            ],
        )
        (sentence,) = reading.describe_chosen(declined, {_NAME: "why"})
        self.assertEqual(
            sentence,
            "On gf180mcuD, nothing rests on Ledare's estimated resistor mismatch, "
            "which its BUILD.bazel declines: no Monte Carlo test's samples have a "
            "unit of `poly_high`. Its BUILD.bazel declines it: why.",
        )
        own = self.recorded(_plan("test_a"), overrides={_NAME: 3.47})
        self.assertEqual(
            reading.estimate_problems(own),
            [
                "estimate_overrides gives 3.47 % µm for estimated_resistor_mismatch "
                "on gf180mcuD, which is Ledare's estimate's own figure; remove it"
            ],
        )


if __name__ == "__main__":
    unittest.main()
