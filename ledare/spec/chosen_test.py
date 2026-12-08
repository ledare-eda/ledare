# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of what a spec check's spec test says and refuses of Ledare's
estimates that the block declines or gives its own figure for
(`reading.estimate_problems`, `reading.describe_chosen`,
`reading.describe_stressed`), on reports that hold them as the runner
records them (ledare/spec/runner/report.rs, `record_chosen`,
`record_netlisted_stress`, `record_read_back`, which its own tests hold):
an estimate of a mismatch as `//ledare/spec/dut:block_under_test` writes it
(`BlockUnderTest.mismatches`), with its device class and the tests whose
samples rest on it."""

from __future__ import annotations

import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path

from ledare import exceptions_pb2
from ledare.circuit import circuit_pb2
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import testing as pdk_testing
from ledare.spec import reading, spec_report_pb2
from ledare.spec.dut import program

_NAME = "estimated_resistor_mismatch"

_EMPTY_PACKAGE = circuit_pb2.Package(
    top="empty",
    modules=[
        circuit_pb2.Module(
            name="empty",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            netlist=circuit_pb2.Netlist(),
        )
    ],
)


class ChosenTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def recorded(
        self,
        tests: Sequence[str],
        declined: frozenset[str] = frozenset(),
        overrides: dict[str, float] = {},
    ) -> spec_report_pb2.SpecReport:
        """A report that records the estimate as the runner does:
        `block_under_test`'s record of it, with its device class and `tests`,
        those whose samples have its cell; none where nothing rests on it
        and the block neither declines nor overrides it."""
        report = spec_report_pb2.SpecReport(pdk="gf180mcuD")
        if tests or declined or overrides:
            with tempfile.TemporaryDirectory() as temporary:
                taken_path = Path(temporary) / "taken.binpb"
                taken_path.write_bytes(
                    exceptions_pb2.TakenEstimates(
                        declined=sorted(declined),
                        overridden=[
                            exceptions_pb2.TakenEstimate(estimate=name, value=value)
                            for name, value in sorted(overrides.items())
                        ],
                    ).SerializeToString(deterministic=True)
                )
                built = program.block_under_test(
                    label="//test:empty",
                    parameters=NoParameters(),
                    requirements=NoRequirements(),
                    pdk=self.pdk,
                    schematic=_EMPTY_PACKAGE,
                    area=False,
                    coupling=False,
                    cases=False,
                    mismatch_estimates=[_NAME],
                    taken_estimates=[taken_path],
                )
            (built_chosen,) = built.mismatches
            chosen = report.chosen.add()
            chosen.CopyFrom(built_chosen)
            chosen.device_class = "poly_high"
            chosen.tests.extend(sorted(tests))
        return report

    def test_records_what_the_block_takes_with_the_tests(self) -> None:
        """Dealt by Ledare's figure, by the block's own, or declined, an
        estimate recorded with the tests whose samples have its cell is
        refused by none of them."""
        for declined, overrides in [
            (frozenset(), {}),
            (frozenset({_NAME}), {}),
            (frozenset(), {_NAME: 2.5}),
        ]:
            report = self.recorded(["test_b", "test_a"], declined, overrides)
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
        declined = self.recorded([], frozenset({_NAME}))
        self.assertEqual(
            reading.estimate_problems(declined),
            [
                "its exceptions file declines estimated_resistor_mismatch "
                "(estimate_decline), but nothing "
                "in the block rests on it on gf180mcuD: no Monte Carlo test's "
                "samples have a unit of `poly_high` (ppolyf_u_1k); remove it"
            ],
        )
        (sentence,) = reading.describe_chosen(declined, {_NAME: "why"})
        self.assertEqual(
            sentence,
            "On gf180mcuD, nothing rests on the PDK package's estimated resistor mismatch, "
            "which its exceptions file declines: no Monte Carlo test's samples have a "
            "unit of `poly_high`. Its exceptions file declines it: why.",
        )
        own = self.recorded(["test_a"], overrides={_NAME: 3.47})
        self.assertEqual(
            reading.estimate_problems(own),
            [
                "its exceptions file gives 3.47 % µm for estimated_resistor_mismatch "
                "on gf180mcuD (estimate_override), which is the PDK package's estimate's own "
                "figure; remove it"
            ],
        )


def _stressed(
    fingers: int, declined: bool = False, own_scale: float = 0.0
) -> spec_report_pb2.SpecReport:
    """A report after layout on gf180mcuD whose `fingers` extracted fingers
    take Ledare's estimate of a finger's stress, as `block.record_stressed`
    records it, declined or scaled, with what three sessions simulated of
    it, as the runner records it (`record_netlisted_stress`): each of its
    MOSFET instances at the scale that the choice gives, and as each session
    read it back from ngspice (`record_read_back`): its fingers at that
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
                "On gf180mcuD, after layout, 6 extracted fingers take the PDK package's "
                "rough estimate of the diffusion's stress (another PDK's figure: "
                "SKY130's coefficients), as GF's cards set it to 0."
            ],
        )
        self.assertEqual(
            reading.describe_stressed(_stressed(6, declined=True), reasons),
            [
                "On gf180mcuD, after layout, 6 extracted fingers are left without "
                "the PDK package's roughly estimated diffusion's stress (another PDK's "
                "figure: SKY130's coefficients). Its exceptions file declines it: why."
            ],
        )
        self.assertEqual(
            reading.describe_stressed(_stressed(1, own_scale=0.5), reasons),
            [
                "On gf180mcuD, after layout, 1 extracted finger takes the block's "
                "own diffusion's stress, 0.5 times the coefficients of the PDK package's "
                "rough estimate (another PDK's figure: SKY130's coefficients). Its "
                "exceptions file gives that scale: why."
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
                "the PDK package's rough estimate (another PDK's figure: SKY130's "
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
                "its exceptions file declines estimated_diffusion_stress "
                "(estimate_decline), but nothing "
                "in the block rests on it on gf180mcuD: no extracted finger is of "
                "its classes; remove it"
            ],
        )
        (sentence,) = reading.describe_stressed(
            _stressed(0, declined=True), {"estimated_diffusion_stress": "why"}
        )
        self.assertEqual(
            sentence,
            "On gf180mcuD, nothing rests on the PDK package's roughly estimated diffusion's "
            "stress, which its exceptions file declines: no extracted finger is of its "
            "classes. Its exceptions file declines it: why.",
        )
        self.assertEqual(
            reading.estimate_problems(_stressed(4, own_scale=1)),
            [
                "its exceptions file gives 1 times the coefficients for "
                "estimated_diffusion_stress on gf180mcuD (estimate_override), which "
                "is the PDK package's rough "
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
                "(ledare/sim/readback.py)",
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
