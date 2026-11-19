"""Output-step reductions and the bench's stimulus on both PDKs."""

from __future__ import annotations

import math
import unittest

import numpy as np

from blocks.mirror_bank import mirror_bank_parameters
from blocks.mirror_bank.mirror_bank import mirror_bank
from blocks.mirror_bank.mirror_bank_bench import MirrorBankBench, step_response
from blocks.mirror_bank.mirror_bank_pb2 import OutputStep
from ledare import analysis
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import value_in
from ledare.spec.bench import use
from ledare.spec.conditions import nominal
from ledare.spec.preparation import prepare


def _times(count: int) -> np.ndarray:
    return np.arange(-1, count - 1, dtype=float) * 1e-9


def _response(
    current: list[float],
    sample_s: tuple[float, ...] = (),
    fractions: tuple[float, ...] = (),
) -> OutputStep:
    return step_response(
        "outd",
        _times(len(current)),
        np.array([0.4] + [1.4] * (len(current) - 1)),
        np.array([0.7, 0.69] + [0.7] * (len(current) - 2)),
        {"outa": np.array(current) * 1e-6},
        sample_s,
        fractions,
    )


class OutputStepTest(unittest.TestCase):
    def test_signed_error_is_interpolated_from_the_initial_current(self) -> None:
        last = float(np.nextafter(_times(5)[-1], math.inf))
        response = _response([10, 12, 10, 8, 10], sample_s=(5e-10, 1.5e-09, last))
        errors = [value_in(e, "1") for e in response.outputs["outa"].error]
        self.assertAlmostEqual(errors[0], 0.1)
        self.assertAlmostEqual(errors[1], -0.1)
        self.assertAlmostEqual(errors[2], 0.0)
        absolute = [value_in(e, "1") for e in response.outputs["outa"].absolute_error]
        self.assertAlmostEqual(absolute[1], 0.1)
        self.assertAlmostEqual(value_in(response.bias_kick, "V"), 0.01)

    def test_recovery_waits_for_the_last_excursion(self) -> None:
        response = _response([10, 12, 10, 12, 10, 10], fractions=(0.05,))
        (settling,) = response.outputs["outa"].settling
        self.assertAlmostEqual(value_in(settling, "s"), 3e-9)

    def test_a_persistent_change_does_not_settle_to_its_new_current(self) -> None:
        response = _response([10, 12, 11, 11], sample_s=(2e-09,), fractions=(0.05,))
        (settling,) = response.outputs["outa"].settling
        self.assertEqual(value_in(settling, "s"), math.inf)
        (error,) = response.outputs["outa"].error
        self.assertAlmostEqual(value_in(error, "1"), 0.1)

    def test_always_inside_the_band_is_zero_and_zero_current_is_undefined(self) -> None:
        (settling,) = (
            _response([10, 10, 10], fractions=(0.01,)).outputs["outa"].settling
        )
        self.assertEqual(value_in(settling, "s"), 0.0)
        for asked in ({"sample_s": (0.0,)}, {"fractions": (0.01,)}):
            with self.subTest(asked=asked):
                outa = _response([0, 1, 0], **asked).outputs["outa"]
                self.assertEqual(len(outa.error), 0)
                self.assertEqual(len(outa.absolute_error), 0)
                self.assertEqual(len(outa.settling), 0)
                # Its waveform is kept.
                self.assertEqual(len(outa.current), 3)

    def test_a_zero_current_output_leaves_the_others_figures(self) -> None:
        response = step_response(
            "outd",
            _times(3),
            np.array([0.4, 1.4, 1.4]),
            np.array([0.7, 0.69, 0.7]),
            {
                "outa": np.array([10, 11, 10]) * 1e-6,
                "outd": np.array([0, 20, 40]) * 1e-6,
            },
            (0.0,),
            (0.05,),
        )
        (error,) = response.outputs["outa"].error
        self.assertAlmostEqual(value_in(error, "1"), 0.1)
        self.assertEqual(len(response.outputs["outa"].settling), 1)
        outd = response.outputs["outd"]
        self.assertEqual((len(outd.error), len(outd.settling)), (0, 0))

    def test_invalid_times_and_bands_are_refused(self) -> None:
        for after in (-1e-9, 2e-9, math.nan, math.inf):
            with self.subTest(after=after):
                with self.assertRaisesRegex(ValueError, "observation window"):
                    _response([10, 11, 10], sample_s=(after,))
        for fraction in (0.0, -0.01, math.nan, math.inf):
            with self.subTest(fraction=fraction):
                with self.assertRaisesRegex(ValueError, "finite and positive"):
                    _response([10, 11, 10], fractions=(fraction,))


class BenchTest(unittest.TestCase):
    def test_output_step_simulates_its_fixture(self) -> None:
        """An output step's transient is its fixture's testbench, the other
        outputs held at half the supply by default, and the operating point
        and the output curve bind the bench's reference current, and the
        curve its supply."""
        name = "gf180mcuD"
        params = mirror_bank_parameters.parameters(name)
        pdk = pdk_lib.load(name)
        (condition,) = nominal.resolve(pdk)
        reference = value_in(params.reference_current, "A")
        bench = MirrorBankBench(mirror_bank(params, pdk), condition, reference)
        level = condition.vdd / 2
        simulation = bench._prepare_output_step(
            "outd", level - 0.5, level + 0.5, 1e-9, 400e-9
        )
        self.assertEqual(
            simulation.bench.package,
            bench.output_step_testbench(
                "outd", level - 0.5, level + 0.5, 1e-9, level
            ).package,
        )
        self.assertEqual(bench.operating_point(level).kwargs["reference"], reference)
        curve = bench.output_curve(2.0, fraction=0.01)
        self.assertEqual(curve.kwargs["reference"], reference)
        self.assertEqual(curve.kwargs["supply"], condition.vdd)

    def test_output_selection_directions_and_time_step(self) -> None:
        """On both PDKs: the ramp reaches its stated endpoints, another
        output can be stepped down, and halving the maximum internal time
        step changes the kick and the error by less than 0.5 %, and
        recovery by at most 0.5 % or two coarse steps."""
        for name in mirror_bank_parameters.PROCESSES:
            params = mirror_bank_parameters.parameters(name)
            pdk = pdk_lib.load(name)
            (condition,) = nominal.resolve(pdk)
            bench = MirrorBankBench(
                mirror_bank(params, pdk),
                condition,
                value_in(params.reference_current, "A"),
            )
            low, high = condition.vdd / 2 - 0.5, condition.vdd / 2 + 0.5
            # Each output's error at 20 ns and at the window's end, and its
            # recovery within 1 % and 0.2 %.
            sample_s, fractions = (2e-08, 4e-07), (0.01, 0.002)
            bench = prepare(
                use(
                    bench,
                    MirrorBankBench.output_step.call(
                        "outd",
                        low,
                        high,
                        1e-9,
                        400e-9,
                        sample_s=sample_s,
                        fractions=fractions,
                    ),
                    MirrorBankBench.output_step.call(
                        "outd",
                        low,
                        high,
                        1e-9,
                        400e-9,
                        max_step_s=50e-12,
                        sample_s=sample_s,
                        fractions=fractions,
                    ),
                    MirrorBankBench.output_step.call(
                        "outc",
                        high,
                        low,
                        1e-9,
                        400e-9,
                        sample_s=sample_s,
                        fractions=fractions,
                    ),
                )
            )
            coarse = bench.output_step(
                "outd", low, high, 1e-9, 400e-9, sample_s=sample_s, fractions=fractions
            )
            fine = bench.output_step(
                "outd",
                low,
                high,
                1e-9,
                400e-9,
                max_step_s=50e-12,
                sample_s=sample_s,
                fractions=fractions,
            )
            falling = bench.output_step(
                "outc", high, low, 1e-9, 400e-9, sample_s=sample_s, fractions=fractions
            )
            # outa's.
            coarse_a, fine_a, falling_a = (
                r.outputs["outa"] for r in (coarse, fine, falling)
            )
            for response, before, after in (
                (coarse, low, high),
                (falling, high, low),
            ):
                outa = response.outputs["outa"]
                with self.subTest(pdk=name, output=response.output):
                    self.assertAlmostEqual(float(response.voltage[0]), before, places=9)
                    self.assertAlmostEqual(float(response.voltage[-1]), after, places=9)
                    self.assertAlmostEqual(
                        analysis.value_at(
                            np.array(response.time), np.array(response.voltage), -0.5e-9
                        ),
                        (before + after) / 2,
                        places=7,
                    )
                    self.assertAlmostEqual(float(response.time[-1]), 400e-9)
                    self.assertTrue(math.isfinite(value_in(outa.error[1], "1")))
                    self.assertGreater(value_in(response.bias_kick, "V"), 1e-3)
                    self.assertLess(value_in(outa.settling[1], "s"), 400e-9)
                    self.assertTrue(
                        all(float(r.current[0]) > 0 for r in response.outputs.values())
                    )
            with self.subTest(pdk=name):
                self.assertGreater(value_in(coarse_a.error[0], "1"), 0.0)
                self.assertLess(value_in(falling_a.error[0], "1"), 0.0)
                self.assertAlmostEqual(
                    value_in(coarse.bias_kick, "V") / value_in(fine.bias_kick, "V"),
                    1,
                    delta=0.005,
                )
                self.assertAlmostEqual(
                    value_in(coarse_a.error[0], "1") / value_in(fine_a.error[0], "1"),
                    1,
                    delta=0.005,
                )
                for coarse_settled, fine_settled in zip(
                    coarse_a.settling, fine_a.settling, strict=True
                ):
                    settled = value_in(fine_settled, "s")
                    self.assertAlmostEqual(
                        value_in(coarse_settled, "s"),
                        settled,
                        delta=max(200e-12, 0.005 * settled),
                    )
            with self.assertRaisesRegex(ValueError, "unknown output"):
                prepare(
                    use(
                        bench,
                        MirrorBankBench.output_step.call(
                            "ibias", low, high, 1e-9, 400e-9
                        ),
                    )
                )
            with self.assertRaisesRegex(ValueError, "finite"):
                prepare(
                    use(
                        bench,
                        MirrorBankBench.output_step.call(
                            "outd", math.nan, high, 1e-9, 400e-9
                        ),
                    )
                )
            with self.assertRaisesRegex(ValueError, "finite and positive"):
                prepare(
                    use(
                        bench,
                        MirrorBankBench.output_step.call("outd", low, high, 0, 400e-9),
                    )
                )
            with self.assertRaisesRegex(ValueError, "max_step_s"):
                prepare(
                    use(
                        bench,
                        MirrorBankBench.output_step.call(
                            "outd", low, high, 1e-9, 400e-9, max_step_s=-1e-12
                        ),
                    )
                )


if __name__ == "__main__":
    unittest.main()
