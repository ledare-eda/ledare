"""Output-step reductions and the bench's stimulus on both PDKs."""

from __future__ import annotations

import math
import unittest
from pathlib import Path

import numpy as np
from python.runfiles import runfiles

from ic.blocks.mirror_bank.mirror_bank import mirror_bank
from ic.blocks.mirror_bank.mirror_bank_bench import MirrorBankBench, OutputStep
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParameters
from ic.ledare import analysis, parameters
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.spec.bench import use
from ic.ledare.spec.conditions import nominal
from ic.ledare.spec.preparation import prepare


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
        self.assertAlmostEqual(response.current_error("outa", 0.5e-9), 0.1)
        self.assertAlmostEqual(response.current_error("outa", 1.5e-9), -0.1)
        self.assertAlmostEqual(
            response.current_error("outa", np.nextafter(response.time[-1], math.inf)),
            0.0,
        )
        self.assertAlmostEqual(response.bias_kick_v, 0.01)

    def test_recovery_waits_for_the_last_excursion(self) -> None:
        response = _response([10, 12, 10, 12, 10, 10])
        self.assertAlmostEqual(response.settling_s("outa", 0.05), 3e-9)

    def test_a_persistent_change_does_not_settle_to_its_new_current(self) -> None:
        response = _response([10, 12, 11, 11])
        self.assertEqual(response.settling_s("outa", 0.05), math.inf)
        self.assertAlmostEqual(response.current_error("outa", 2e-9), 0.1)

    def test_always_inside_the_band_is_zero_and_zero_current_is_undefined(self) -> None:
        self.assertEqual(_response([10, 10, 10]).settling_s("outa", 0.01), 0.0)
        for measure in (
            lambda r: r.current_error("outa", 0.0),
            lambda r: r.settling_s("outa", 0.01),
        ):
            with self.assertRaisesRegex(ValueError, "nonzero"):
                measure(_response([0, 1, 0]))

    def test_invalid_times_and_bands_are_refused(self) -> None:
        response = _response([10, 11, 10])
        for after in (-1e-9, 2e-9, math.nan, math.inf):
            with self.subTest(after=after):
                with self.assertRaisesRegex(ValueError, "observation window"):
                    response.current_error("outa", after)
        for fraction in (0.0, -0.01, math.nan, math.inf):
            with self.subTest(fraction=fraction):
                with self.assertRaisesRegex(ValueError, "finite and positive"):
                    response.settling_s("outa", fraction)


class BenchTest(unittest.TestCase):
    def test_output_selection_directions_and_time_step(self) -> None:
        """On both PDKs: the ramp reaches its stated endpoints, another
        output can be stepped down, and halving the maximum internal time
        step changes the kick and the error by less than 0.5 %, and
        recovery by at most 0.5 % or two coarse steps."""
        files = runfiles.Create()
        assert files is not None
        for name in ("gf180mcuD", "sky130A"):
            path = f"_main/ic/blocks/mirror_bank/parameters/{name}.textproto"
            located = files.Rlocation(path)
            assert located is not None
            params = parameters.parse(
                Path(located).read_text(), MirrorBankParameters, path
            )
            pdk = pdk_lib.load(name)
            (condition,) = nominal.resolve(pdk)
            bench = MirrorBankBench(
                mirror_bank(params, pdk), condition, params.reference_current.amperes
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
                        math.isfinite(response.current_error("outa", 400e-9))
                    )
                    self.assertGreater(response.bias_kick_v, 1e-3)
                    self.assertLess(response.settling_s("outa", 0.002), 400e-9)
                    self.assertTrue(
                        all(float(i[0]) > 0 for i in response.currents.values())
                    )
            with self.subTest(pdk=name):
                self.assertGreater(coarse.current_error("outa", 20e-9), 0.0)
                self.assertLess(falling.current_error("outa", 20e-9), 0.0)
                self.assertAlmostEqual(
                    coarse.bias_kick_v / fine.bias_kick_v, 1, delta=0.005
                )
                self.assertAlmostEqual(
                    coarse.current_error("outa", 20e-9)
                    / fine.current_error("outa", 20e-9),
                    1,
                    delta=0.005,
                )
                for fraction in (0.01, 0.002):
                    settled = fine.settling_s("outa", fraction)
                    self.assertAlmostEqual(
                        coarse.settling_s("outa", fraction),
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
