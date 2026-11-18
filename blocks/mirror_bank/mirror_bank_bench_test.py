"""Output-step reductions and the bench's stimulus on both PDKs."""

from __future__ import annotations

import math
import unittest

import numpy as np

from blocks.mirror_bank import mirror_bank_parameters
from blocks.mirror_bank.mirror_bank import mirror_bank
from blocks.mirror_bank.mirror_bank_bench import MirrorBankBench, OutputStep
from ledare import analysis
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import value_in
from ledare.spec.bench import use
from ledare.spec.conditions import nominal
from ledare.spec.preparation import prepare


def _response(current: list[float]) -> OutputStep:
    return OutputStep(
        output="outd",
        time=np.arange(-1, len(current) - 1, dtype=float) * 1e-9,
        voltage=np.array([0.4] + [1.4] * (len(current) - 1)),
        bias_voltage=np.array([0.7, 0.69] + [0.7] * (len(current) - 2)),
        currents={"outa": np.array(current) * 1e-6},
    )


class OutputStepTest(unittest.TestCase):
    def test_signed_error_is_interpolated_from_the_initial_current(self) -> None:
        response = _response([10, 12, 10, 8, 10])
        self.assertAlmostEqual(
            value_in(response.current_error("outa", 5e-10), "1"), 0.1
        )
        self.assertAlmostEqual(
            value_in(response.current_error("outa", 1.5e-09), "1"), -0.1
        )
        self.assertAlmostEqual(
            value_in(
                response.current_error(
                    "outa", np.nextafter(response.time[-1], math.inf)
                ),
                "1",
            ),
            0.0,
        )
        self.assertAlmostEqual(value_in(response.bias_kick, "V"), 0.01)

    def test_recovery_waits_for_the_last_excursion(self) -> None:
        response = _response([10, 12, 10, 12, 10, 10])
        self.assertAlmostEqual(value_in(response.settling("outa", 0.05), "s"), 3e-9)

    def test_a_persistent_change_does_not_settle_to_its_new_current(self) -> None:
        response = _response([10, 12, 11, 11])
        self.assertEqual(value_in(response.settling("outa", 0.05), "s"), math.inf)
        self.assertAlmostEqual(
            value_in(response.current_error("outa", 2e-09), "1"), 0.1
        )

    def test_always_inside_the_band_is_zero_and_zero_current_is_undefined(self) -> None:
        self.assertEqual(
            value_in(_response([10, 10, 10]).settling("outa", 0.01), "s"), 0.0
        )
        for measure in (
            lambda r: value_in(r.current_error("outa", 0.0), "1"),
            lambda r: value_in(r.settling("outa", 0.01), "s"),
        ):
            with self.assertRaisesRegex(ValueError, "nonzero"):
                measure(_response([0, 1, 0]))

    def test_invalid_times_and_bands_are_refused(self) -> None:
        response = _response([10, 11, 10])
        for after in (-1e-9, 2e-9, math.nan, math.inf):
            with self.subTest(after=after):
                with self.assertRaisesRegex(ValueError, "observation window"):
                    value_in(response.current_error("outa", after), "1")
        for fraction in (0.0, -0.01, math.nan, math.inf):
            with self.subTest(fraction=fraction):
                with self.assertRaisesRegex(ValueError, "finite and positive"):
                    value_in(response.settling("outa", fraction), "s")


class BenchTest(unittest.TestCase):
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
            bench = prepare(
                use(
                    bench,
                    MirrorBankBench.output_step.call("outd", low, high, 1e-9, 400e-9),
                    MirrorBankBench.output_step.call(
                        "outd", low, high, 1e-9, 400e-9, max_step_s=50e-12
                    ),
                    MirrorBankBench.output_step.call("outc", high, low, 1e-9, 400e-9),
                )
            )
            coarse = bench.output_step("outd", low, high, 1e-9, 400e-9)
            fine = bench.output_step("outd", low, high, 1e-9, 400e-9, max_step_s=50e-12)
            falling = bench.output_step("outc", high, low, 1e-9, 400e-9)
            for response, before, after in (
                (coarse, low, high),
                (falling, high, low),
            ):
                with self.subTest(pdk=name, output=response.output):
                    self.assertAlmostEqual(float(response.voltage[0]), before, places=9)
                    self.assertAlmostEqual(float(response.voltage[-1]), after, places=9)
                    self.assertAlmostEqual(
                        analysis.value_at(response.time, response.voltage, -0.5e-9),
                        (before + after) / 2,
                        places=7,
                    )
                    self.assertAlmostEqual(float(response.time[-1]), 400e-9)
                    self.assertTrue(
                        math.isfinite(
                            value_in(response.current_error("outa", 4e-07), "1")
                        )
                    )
                    self.assertGreater(value_in(response.bias_kick, "V"), 1e-3)
                    self.assertLess(
                        value_in(response.settling("outa", 0.002), "s"), 400e-9
                    )
                    self.assertTrue(
                        all(float(i[0]) > 0 for i in response.currents.values())
                    )
            with self.subTest(pdk=name):
                self.assertGreater(
                    value_in(coarse.current_error("outa", 2e-08), "1"), 0.0
                )
                self.assertLess(
                    value_in(falling.current_error("outa", 2e-08), "1"), 0.0
                )
                self.assertAlmostEqual(
                    value_in(coarse.bias_kick, "V") / value_in(fine.bias_kick, "V"),
                    1,
                    delta=0.005,
                )
                self.assertAlmostEqual(
                    value_in(coarse.current_error("outa", 2e-08), "1")
                    / value_in(fine.current_error("outa", 2e-08), "1"),
                    1,
                    delta=0.005,
                )
                for fraction in (0.01, 0.002):
                    settled = value_in(fine.settling("outa", fraction), "s")
                    self.assertAlmostEqual(
                        value_in(coarse.settling("outa", fraction), "s"),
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
