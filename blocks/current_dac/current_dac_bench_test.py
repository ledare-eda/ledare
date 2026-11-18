"""Independent code-error reductions and the bench's actual stimulus."""

from __future__ import annotations

import math
import unittest
from dataclasses import replace

import numpy as np

from blocks.current_dac import current_dac_parameters
from blocks.current_dac.current_dac import current_dac
from blocks.current_dac.current_dac_bench import (
    CodeTransition,
    CurrentDacBench,
    TransferCurve,
)
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import value_in
from ledare.sim.simulator import Op
from ledare.spec.bench import use
from ledare.spec.conditions import nominal
from ledare.spec.preparation import prepare
from tools.python import sharded_unittest

_REFERENCE_A = 5e-6


def _bench(name: str, *, supply_scale: float = 1.0) -> CurrentDacBench:
    params = current_dac_parameters.parameters(name)
    pdk = pdk_lib.load(name)
    (condition,) = nominal.resolve(pdk)
    return CurrentDacBench(
        current_dac(params, pdk),
        replace(condition, supply_scale=supply_scale),
        value_in(params.reference_current, "A"),
    )


def _curve(differential_lsb: np.ndarray) -> TransferCurve:
    return TransferCurve(
        outp_a=(4 + differential_lsb) * _REFERENCE_A,
        outn_a=(4 - differential_lsb) * _REFERENCE_A,
        input_voltage_v=np.full(8, 0.7),
        supply_current_a=np.zeros(8),
        reference_a=_REFERENCE_A,
    )


def _weighted(msb: float) -> TransferCurve:
    codes = np.arange(8)
    positive = (codes & 1) + 2 * ((codes >> 1) & 1) + msb * ((codes >> 2) & 1)
    negative = 1 + 1 + 2 + msb - positive
    return TransferCurve(
        outp_a=positive * _REFERENCE_A,
        outn_a=negative * _REFERENCE_A,
        input_voltage_v=np.full(8, 0.7),
        supply_current_a=np.zeros(8),
        reference_a=_REFERENCE_A,
    )


def _transition(errors_lsb: list[float]) -> CodeTransition:
    error_a = np.array(errors_lsb) * 2 * _REFERENCE_A
    return CodeTransition(
        before_code=3,
        after_code=4,
        time=np.arange(-1, len(errors_lsb) - 1, dtype=float) * 1e-9,
        outp_a=4 * _REFERENCE_A + error_a / 2,
        outn_a=4 * _REFERENCE_A - error_a / 2,
        bias_voltage_v=np.array([0.7, 0.71] + [0.7] * (len(errors_lsb) - 2)),
        final_differential_a=0.0,
        reference_a=_REFERENCE_A,
    )


class TransferCurveTest(unittest.TestCase):
    def test_ideal_array_and_affine_gain_and_offset(self) -> None:
        """Fitting removes gain/offset from INL, while absolute checks retain them."""
        ideal = _curve(np.arange(8, dtype=float) - 4)
        shifted = _curve(1.1 * np.arange(8, dtype=float) - 4 + 0.2)
        for curve in (ideal, shifted):
            np.testing.assert_allclose(
                [value_in(q, "LSB") for q in curve.dnl], np.zeros(7), atol=1e-14
            )
            np.testing.assert_allclose(
                [value_in(q, "LSB") for q in curve.inl], np.zeros(8), atol=1e-14
            )
            np.testing.assert_allclose(
                [value_in(i, "A") for i in curve.current_budget], 9 * _REFERENCE_A
            )
        self.assertAlmostEqual(ideal.endpoint_lsb_a, 2 * _REFERENCE_A)
        self.assertAlmostEqual(value_in(ideal.gain_error, "1"), 0)
        self.assertAlmostEqual(value_in(ideal.offset, "LSB"), 0)
        self.assertAlmostEqual(value_in(shifted.gain_error, "1"), 0.1)
        self.assertAlmostEqual(value_in(shifted.offset, "LSB"), 0.2)

    def test_weighted_msb_error_is_signed_and_normalized_by_seven_steps(self) -> None:
        """A +0.7-unit MSB gives one large positive DNL and six negative ones."""
        curve = _weighted(4.7)
        np.testing.assert_allclose(
            [value_in(q, "LSB") for q in curve.dnl],
            np.array([-1, -1, -1, 6, -1, -1, -1]) / 11,
            atol=1e-14,
        )
        np.testing.assert_allclose(
            [value_in(q, "LSB") for q in curve.inl],
            np.array([0, -1, -2, -3, 3, 2, 1, 0]) / 11,
            atol=1e-14,
        )
        self.assertAlmostEqual(value_in(curve.gain_error, "1"), 0.1)
        self.assertAlmostEqual(value_in(curve.offset, "LSB"), -0.35)
        self.assertAlmostEqual(value_in(curve.linearity()["dnl_3_4"], "LSB"), 6 / 11)
        self.assertAlmostEqual(value_in(curve.linearity()["inl_3"], "LSB"), -3 / 11)
        self.assertAlmostEqual(value_in(curve.linearity()["inl_4"], "LSB"), 3 / 11)
        # The endpoint line's own codes, 0 in every realization, aren't measured.
        self.assertEqual(
            [key for key in curve.linearity() if key.startswith("inl_")],
            [f"inl_{code}" for code in range(1, 7)],
        )

    def test_signed_code_errors_keep_the_odd_part_of_a_gradient(self) -> None:
        """Differentiate each code before selecting its absolute worst value."""
        step = 1e-3
        positive = {
            name: value_in(q, "LSB")
            for name, q in _weighted(4 + step).linearity().items()
        }
        negative = {
            name: value_in(q, "LSB")
            for name, q in _weighted(4 - step).linearity().items()
        }
        slopes = {key: (positive[key] - negative[key]) / (2 * step) for key in positive}
        self.assertAlmostEqual(slopes["dnl_3_4"], 6 / 7, delta=1e-7)
        self.assertAlmostEqual(slopes["dnl_0_1"], -1 / 7, delta=1e-7)
        self.assertAlmostEqual(slopes["inl_3"], -3 / 7, delta=1e-7)
        self.assertAlmostEqual(slopes["inl_4"], 3 / 7, delta=1e-7)

    def test_a_reversed_transfer_cannot_report_valid_linearity(self) -> None:
        curve = _curve(4 - np.arange(8, dtype=float))
        with self.assertRaisesRegex(ValueError, "positive"):
            _ = curve.dnl


class CodeTransitionTest(unittest.TestCase):
    def test_error_is_signed_interpolated_and_uses_independent_final_dc(self) -> None:
        response = _transition([2, 0.2, 0, -0.2, 0])
        self.assertAlmostEqual(value_in(response.error(5e-10), "LSB"), 0.1)
        self.assertAlmostEqual(value_in(response.error(1.5e-09), "LSB"), -0.1)
        self.assertAlmostEqual(value_in(response.bias_kick, "V"), 0.01)
        self.assertAlmostEqual(
            value_in(response.residual_charge(5e-10), "C"), 7.5e-16, delta=1e-28
        )
        persistent = _transition([2, 0.2, 0.1, 0.1])
        self.assertAlmostEqual(value_in(persistent.error(2e-09), "LSB"), 0.1)
        self.assertEqual(value_in(persistent.settling(0.05), "s"), math.inf)

    def test_settling_waits_for_the_last_excursion_after_the_edges(self) -> None:
        response = _transition([2, 0.2, 0, 0.2, 0, 0])
        self.assertAlmostEqual(value_in(response.settling(0.05), "s"), 3e-9)
        self.assertEqual(value_in(_transition([2, 0, 0, 0]).settling(0.05), "s"), 0)


class BenchTest(unittest.TestCase):
    def test_transfer_simulates_each_codes_own_testbench(self) -> None:
        """An operating point of each code's testbench, in code order, which
        merging simulates in one session: they differ only in their
        controls' sources."""
        bench = _bench("gf180mcuD")
        level = bench.condition.vdd / 2
        simulations = bench._prepare_transfer()
        self.assertEqual(len(simulations), 8)
        for code, simulation in enumerate(simulations):
            with self.subTest(code=code):
                self.assertEqual(
                    simulation.bench.package, bench.testbench(code, level).package
                )
                self.assertEqual([type(a) for a in simulation.analyses], [Op])
                assert isinstance(simulation.analyses[0], Op)
                self.assertEqual(dict(simulation.analyses[0].sources), {})
        (first, shared), *others = [s.shared_request() for s in simulations]
        self.assertGreater(shared, 0)
        for request, length in others:
            self.assertEqual(request.deck[:length], first.deck[:shared])

    def test_clamps_and_controls(self) -> None:
        """The outputs at their clamps' voltages and every control at its
        code's level, on both PDKs."""
        for name in current_dac_parameters.PROCESSES:
            bench = _bench(name)
            condition = bench.condition
            with self.subTest(pdk=name):
                (point,) = condition._simulator.run(
                    bench.testbench(
                        5,
                        0.35 * condition.vdd,
                        output_negative_voltage=0.65 * condition.vdd,
                    ),
                    [Op()],
                )
                self.assertAlmostEqual(point.scalar_v("outp"), 0.35 * condition.vdd)
                self.assertAlmostEqual(point.scalar_v("outn"), 0.65 * condition.vdd)
                for control, high in (
                    ("a", True),
                    ("an", False),
                    ("b", False),
                    ("bn", True),
                    ("c", True),
                    ("cn", False),
                ):
                    self.assertAlmostEqual(
                        point.scalar_v(control), condition.vdd if high else 0.0
                    )

    def test_current_is_conserved(self) -> None:
        """Each output's current rises or falls with the code, and their sum
        stays the array's, on both PDKs."""
        for name in current_dac_parameters.PROCESSES:
            bench = _bench(name)
            reference = bench.reference
            with self.subTest(pdk=name):
                curve = prepare(use(bench, CurrentDacBench.transfer.call())).transfer()
                self.assertTrue(np.all(np.diff(curve.outp_a) > 0))
                self.assertTrue(np.all(np.diff(curve.outn_a) < 0))
                total = curve.outp_a + curve.outn_a
                self.assertLess(float(np.ptp(total)), 1e-3 * reference)
                np.testing.assert_allclose(total, 8 * reference, rtol=0.03)

    def test_every_code_sees_one_realization(self) -> None:
        """A Monte Carlo sample's transfer sees one realization of M0 at
        every code, and another sample a different one, on both PDKs."""
        for name in current_dac_parameters.PROCESSES:
            bench = _bench(name)
            condition, reference = bench.condition, bench.reference
            with self.subTest(pdk=name):
                # Each code must see the same physical realization of M0.
                # A second seed must differ, so a disabled mismatch model
                # cannot make this correlation check pass vacuously.
                first_sample, second_sample = [
                    replace(condition, sample=k, mismatch=True) for k in (1, 2)
                ]
                sampled = prepare(
                    use(
                        CurrentDacBench(bench.dut, first_sample, reference),
                        CurrentDacBench.transfer.call(),
                    )
                ).transfer()
                another = prepare(
                    use(
                        CurrentDacBench(bench.dut, second_sample, reference),
                        CurrentDacBench.operating_point.call(0, condition.vdd / 2),
                    )
                ).operating_point(0, condition.vdd / 2)
                self.assertLess(float(np.ptp(sampled.input_voltage_v)), 1e-8)
                self.assertGreater(
                    abs(
                        float(sampled.input_voltage_v[0])
                        - value_in(another.input_voltage, "V")
                    ),
                    1e-6,
                )


class TransitionTest(unittest.TestCase):
    def test_transitions_converge(self) -> None:
        """A code's transition up and down settles to the operating points
        of its codes, alike at a finer step, on both PDKs."""
        for name in current_dac_parameters.PROCESSES:
            bench = _bench(name)
            condition, reference = bench.condition, bench.reference
            with self.subTest(pdk=name):
                coarse = prepare(
                    use(bench, CurrentDacBench.transition.call(3, 4))
                ).transition(3, 4)
                fine = prepare(
                    use(bench, CurrentDacBench.transition.call(3, 4, max_step_s=5e-11))
                ).transition(3, 4, max_step_s=5e-11)
                falling = prepare(
                    use(bench, CurrentDacBench.transition.call(4, 3))
                ).transition(4, 3)
                loaded_points = {
                    code: prepare(
                        use(
                            bench,
                            CurrentDacBench.operating_point.call(
                                code, condition.vdd / 2, receiver_resistance_ohms=100
                            ),
                        )
                    ).operating_point(
                        code, condition.vdd / 2, receiver_resistance_ohms=100
                    )
                    for code in (3, 4)
                }
                for response in (coarse, falling):
                    before, after = response.before_code, response.after_code
                    self.assertAlmostEqual(
                        float(response.differential_a[0]),
                        value_in(loaded_points[before].differential, "A"),
                        delta=1e-6 * reference,
                    )
                    self.assertAlmostEqual(
                        response.final_differential_a,
                        value_in(loaded_points[after].differential, "A"),
                        delta=1e-6 * reference,
                    )
                    self.assertLess(abs(value_in(response.error(6e-07), "LSB")), 0.1)
                    self.assertAlmostEqual(float(response.time[-1]), 600e-9)
                self.assertGreater(
                    float(coarse.differential_a[-1] - coarse.differential_a[0]), 0
                )
                self.assertLess(
                    float(falling.differential_a[-1] - falling.differential_a[0]), 0
                )
                self.assertAlmostEqual(
                    value_in(coarse.error(5e-07), "LSB"),
                    value_in(fine.error(5e-07), "LSB"),
                    delta=0.005,
                )
                self.assertLessEqual(value_in(coarse.settling(0.05), "s"), 500e-9)
                self.assertLessEqual(value_in(fine.settling(0.05), "s"), 500e-9)
                self.assertGreater(value_in(coarse.drive_energy, "J"), 0)
                self.assertAlmostEqual(
                    value_in(coarse.drive_energy, "J"),
                    value_in(fine.drive_energy, "J"),
                    delta=0.05 * value_in(fine.drive_energy, "J"),
                )


class EdgeTest(unittest.TestCase):
    def test_the_edge_converges(self) -> None:
        """The nanosecond peak and the initial band entry, at two fine steps
        and with the trapezoidal method, on both PDKs."""
        for name in current_dac_parameters.PROCESSES:
            bench = _bench(name)
            with self.subTest(pdk=name):
                # The transitions' sampled recovery (TransitionTest)
                # converges with a coarser step than the nanosecond peak and
                # initial band entry. Refine those measurements in a shorter
                # window.
                peak_coarse = prepare(
                    use(
                        bench,
                        CurrentDacBench.transition.call(
                            3, 4, observe_s=5e-08, max_step_s=2e-11
                        ),
                    )
                ).transition(3, 4, observe_s=5e-08, max_step_s=2e-11)
                peak_fine = prepare(
                    use(
                        bench,
                        CurrentDacBench.transition.call(
                            3, 4, observe_s=5e-08, max_step_s=1e-11
                        ),
                    )
                ).transition(3, 4, observe_s=5e-08, max_step_s=1e-11)
                self.assertAlmostEqual(
                    value_in(peak_coarse.bias_kick, "V"),
                    value_in(peak_fine.bias_kick, "V"),
                    delta=max(1e-6, 0.01 * value_in(peak_fine.bias_kick, "V")),
                )
                self.assertAlmostEqual(
                    value_in(peak_coarse.settling(0.05), "s"),
                    value_in(peak_fine.settling(0.05), "s"),
                    delta=50e-12,
                )
                self.assertAlmostEqual(
                    value_in(peak_coarse.drive_energy, "J"),
                    value_in(peak_fine.drive_energy, "J"),
                    delta=0.02 * value_in(peak_fine.drive_energy, "J"),
                )
                # A second integration method guards against Gear merely
                # damping a real edge response. Compare at a refined step.
                trapezoidal = prepare(
                    use(
                        bench,
                        CurrentDacBench.transition.call(
                            3,
                            4,
                            observe_s=50e-9,
                            max_step_s=10e-12,
                            method="trapezoidal",
                        ),
                    )
                ).transition(
                    3, 4, observe_s=50e-9, max_step_s=10e-12, method="trapezoidal"
                )
                self.assertAlmostEqual(
                    value_in(peak_fine.bias_kick, "V"),
                    value_in(trapezoidal.bias_kick, "V"),
                    delta=max(1e-6, 0.01 * value_in(trapezoidal.bias_kick, "V")),
                )
                self.assertAlmostEqual(
                    value_in(peak_fine.drive_energy, "J"),
                    value_in(trapezoidal.drive_energy, "J"),
                    delta=0.02 * value_in(trapezoidal.drive_energy, "J"),
                )


class FiniteReceiverTest(unittest.TestCase):
    def test_finite_receiver_has_no_late_raw_current_excursions(self) -> None:
        """A sampled interpolation must not conceal alternating late errors.

        At GF180's high nominal-corner supply, the full-scale transition
        with a zero-impedance clamp exhibited trapezoidal numerical ringing.
        Check every late raw sample with the stated 100-ohm receiver, and
        repeat with a 50 ps maximum time step.
        """
        bench = _bench("gf180mcuD", supply_scale=1.1)
        coarse = prepare(use(bench, CurrentDacBench.transition.call(0, 7))).transition(
            0, 7
        )
        fine = prepare(
            use(bench, CurrentDacBench.transition.call(0, 7, max_step_s=5e-11))
        ).transition(0, 7, max_step_s=5e-11)
        for response in (coarse, fine):
            late = response.time >= 500e-9
            self.assertGreater(int(np.count_nonzero(late)), 100)
            error_lsb = (
                response.differential_a[late] - response.final_differential_a
            ) / (2 * bench.reference)
            self.assertLess(float(np.max(np.abs(error_lsb))), 0.05)
            self.assertLessEqual(value_in(response.settling(0.05), "s"), 500e-9)
        self.assertAlmostEqual(
            value_in(coarse.error(5e-07), "LSB"),
            value_in(fine.error(5e-07), "LSB"),
            delta=0.005,
        )


if __name__ == "__main__":
    sharded_unittest.main()
