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


def _stressed(
    fingers: int, declined: bool = False, own_scale: float = 0.0
) -> spec_report_pb2.SpecReport:
    """A report after layout on gf180mcuD whose `fingers` extracted fingers
    take Ledare's estimate of a finger's stress, as `runner.record_stressed`
    records it, declined or scaled, with what three sessions simulated of
    it, as `runner.record_netlisted_stress` records it: each of its MOSFET
    instances at the scale that the choice gives, and as each session read
    it back from ngspice (`runner.record_read_back`): its fingers at that
    scale."""
    report = spec_report_pb2.SpecReport(
        pdk="gf180mcuD", netlist=spec_report_pb2.SpecReport.EXTRACTED
    )
    report.stressed.add(
        estimate="estimated_diffusion_stress",
        phrase="diffusion's stress",
        firmness="Ledare's rough estimate",
        estimated="Ledare's roughly estimated",
        basis="another PDK's figure",
        source="SKY130's coefficients",
        missing="GF's cards set it to 0",
        fingers=fingers,
        declined=declined,
        own_scale=own_scale,
        sessions=3,
        instances=3 * fingers,
        scaled=3 * fingers,
        scales=[0.0 if declined else own_scale or 1.0],
        read_back_sessions=3,
        read_back_instances=3 * fingers,
        read_back_fingers=3 * fingers,
        read_back_scales=[0.0 if declined else own_scale or 1.0] if fingers else [],
    )
    return report


class StressedTest(unittest.TestCase):
    """What the spec test says and refuses of an estimate of a finger's
    stress that the block declines or scales (`reading.describe_stressed`,
    `reading.estimate_problems`)."""

    def test_says_what_the_fingers_take_with_the_reason(self) -> None:
        reasons = {"estimated_diffusion_stress": "why"}
        self.assertEqual(
            reading.describe_stressed(_stressed(6), reasons),
            [
                "On gf180mcuD, after layout, 6 extracted fingers take Ledare's "
                "rough estimate of the diffusion's stress (another PDK's figure: "
                "SKY130's coefficients), as GF's cards set it to 0."
            ],
        )
        self.assertEqual(
            reading.describe_stressed(_stressed(6, declined=True), reasons),
            [
                "On gf180mcuD, after layout, 6 extracted fingers are left without "
                "Ledare's roughly estimated diffusion's stress (another PDK's "
                "figure: SKY130's coefficients). Its BUILD.bazel declines it: why."
            ],
        )
        self.assertEqual(
            reading.describe_stressed(_stressed(1, own_scale=0.5), reasons),
            [
                "On gf180mcuD, after layout, 1 extracted finger takes the block's "
                "own diffusion's stress, 0.5 times the coefficients of Ledare's "
                "rough estimate (another PDK's figure: SKY130's coefficients). Its "
                "BUILD.bazel gives that scale: why."
            ],
        )
        self.assertEqual(
            reading.describe_stressed(
                _stressed(6, own_scale=0.5),
                swept=["estimated_diffusion_stress"],
                counted=False,
            ),
            [
                "On gf180mcuD, after layout, its extracted fingers take the "
                "sweep's own diffusion's stress, 0.5 times the coefficients of "
                "Ledare's rough estimate (another PDK's figure: SKY130's "
                "coefficients). The sweep's file gives that scale."
            ],
        )
        for report in (_stressed(6), _stressed(6, True), _stressed(6, own_scale=0.5)):
            self.assertEqual(reading.estimate_problems(report), [])

    def test_refuses_one_that_nothing_rests_on_or_its_own_scale(self) -> None:
        """A decline or a scale of an estimate that no extracted finger is
        of its classes takes is refused, as a mismatch's is, and so is a
        scale of 1, the estimate's own."""
        self.assertEqual(
            reading.estimate_problems(_stressed(0, declined=True)),
            [
                "declined_estimates lists estimated_diffusion_stress, but nothing "
                "in the block rests on it on gf180mcuD: no extracted finger is of "
                "its classes; remove it"
            ],
        )
        (sentence,) = reading.describe_stressed(
            _stressed(0, declined=True), {"estimated_diffusion_stress": "why"}
        )
        self.assertEqual(
            sentence,
            "On gf180mcuD, nothing rests on Ledare's roughly estimated diffusion's "
            "stress, which its BUILD.bazel declines: no extracted finger is of its "
            "classes. Its BUILD.bazel declines it: why.",
        )
        self.assertEqual(
            reading.estimate_problems(_stressed(4, own_scale=1)),
            [
                "estimate_overrides gives 1 times the coefficients for "
                "estimated_diffusion_stress on gf180mcuD, which is Ledare's rough "
                "estimate's own scale; remove it"
            ],
        )
        self.assertEqual(len(reading.estimate_problems(_stressed(0, own_scale=1))), 2)

    def test_refuses_what_ngspice_simulated_otherwise_than_the_choice(
        self,
    ) -> None:
        """A session that read nothing back, a problem that a read-back
        found, a scale that ngspice's delvto shows other than the choice's,
        and fingers of which ngspice shifted none are refused, each with
        what the report records."""
        unread = _stressed(6)
        unread.stressed[0].read_back_sessions = 2
        found = _stressed(6)
        found.stressed[0].read_back_problems[:] = ["session 1: seed 0: x0: delvto 0"]
        other = _stressed(6, declined=True)
        other.stressed[0].read_back_scales[:] = [0.0, 1.0]
        unshifted = _stressed(6)
        unshifted.stressed[0].read_back_fingers = 0
        unshifted.stressed[0].read_back_scales[:] = []
        for report, problem in (
            (
                unread,
                "1 of the check's 3 sessions on gf180mcuD that simulate extracted "
                "MOSFETs read nothing back of what ngspice simulated of "
                "estimated_diffusion_stress, which is what holds it "
                "(ic/ledare/sim/readback.py)",
            ),
            (
                found,
                "ngspice didn't simulate estimated_diffusion_stress as the check's "
                "netlist on gf180mcuD states it: session 1: seed 0: x0: delvto 0",
            ),
            (
                other,
                "ngspice simulated the check's extracted fingers on gf180mcuD at "
                "estimated_diffusion_stress's scale 1, where the block's choice "
                "gives 0",
            ),
            (
                unshifted,
                "ngspice shifted none of the check's 6 extracted fingers on "
                "gf180mcuD by estimated_diffusion_stress: none has sa and sb as "
                "ngspice has them",
            ),
        ):
            with self.subTest(problem=problem):
                self.assertEqual(reading.estimate_problems(report), [problem])

    def test_refuses_sessions_without_the_scale_that_the_choice_gives(
        self,
    ) -> None:
        """A session that simulates an extracted MOSFET at another scale
        than the block's choice gives, or without a scale, as the netlister
        wrote them, is refused."""
        declined = _stressed(6, declined=True)
        declined.stressed[0].scales[:] = [0.0, 1.0]
        unscaled = _stressed(6)
        unscaled.stressed[0].scaled = 15
        self.assertEqual(
            reading.estimate_problems(declined),
            [
                "the check's sessions on gf180mcuD simulate extracted MOSFETs at "
                "estimated_diffusion_stress's scale 1, where the block's choice "
                "gives 0"
            ],
        )
        self.assertEqual(
            reading.estimate_problems(unscaled),
            [
                "3 of the extracted MOSFET instances that the check's 3 sessions on "
                "gf180mcuD simulate carry no scale of estimated_diffusion_stress, "
                "which the PDK's subcircuits take as 0"
            ],
        )


if __name__ == "__main__":
    unittest.main()
