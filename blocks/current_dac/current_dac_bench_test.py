"""Independent code-error reductions and the bench's actual stimulus."""

from __future__ import annotations

import math
import unittest
from dataclasses import replace
from typing import TypeVar

import numpy as np

from blocks.current_dac import current_dac_parameters
from blocks.current_dac.current_dac import current_dac
from blocks.current_dac.current_dac_bench import (
    CurrentDacBench,
    code_transition,
    transfer_curve,
)
from blocks.current_dac.current_dac_pb2 import CodeTransition, TransferCurve
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import value_in
from ledare.sim.simulator import Op
from ledare.spec.bench import MeasurementCall, use
from ledare.spec.conditions import nominal
from ledare.spec.preparation import prepare
from tools.python import sharded_unittest

T = TypeVar("T")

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
    return transfer_curve(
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
    return transfer_curve(
        outp_a=positive * _REFERENCE_A,
        outn_a=negative * _REFERENCE_A,
        input_voltage_v=np.full(8, 0.7),
        supply_current_a=np.zeros(8),
        reference_a=_REFERENCE_A,
    )


def _transition(
    errors_lsb: list[float],
    sample_s: tuple[float, ...] = (),
    band_lsb: float | None = None,
) -> CodeTransition:
    error_a = np.array(errors_lsb) * 2 * _REFERENCE_A
    return code_transition(
        before_code=3,
        after_code=4,
        time=np.arange(-1, len(errors_lsb) - 1, dtype=float) * 1e-9,
        outp_a=4 * _REFERENCE_A + error_a / 2,
        outn_a=4 * _REFERENCE_A - error_a / 2,
        bias_voltage_v=np.array([0.7, 0.71] + [0.7] * (len(errors_lsb) - 2)),
        final_differential_a=0.0,
        reference_a=_REFERENCE_A,
        sample_s=sample_s,
        band_lsb=band_lsb,
    )


def _measure(bench: CurrentDacBench, call: MeasurementCall[CurrentDacBench, T]) -> T:
    """`call`'s result on `bench`, simulated alone."""
    return call.read(prepare(use(bench, call)))


def _linearity(curve: TransferCurve) -> dict[str, float]:
    """The curve's signed errors by name, in LSB."""
    return {name: value_in(q, "LSB") for name, q in curve.linearity.items()}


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
        self.assertAlmostEqual(value_in(ideal.lsb, "A"), 2 * _REFERENCE_A)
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
        linearity = _linearity(curve)
        self.assertAlmostEqual(linearity["dnl_3_4"], 6 / 11)
        self.assertAlmostEqual(linearity["inl_3"], -3 / 11)
        self.assertAlmostEqual(linearity["inl_4"], 3 / 11)
        # Every step's DNL, and the INL but of the endpoint line's own
        # codes, 0 in every realization.
        self.assertEqual(
            sorted(linearity),
            [f"dnl_{code}_{code + 1}" for code in range(7)]
            + [f"inl_{code}" for code in range(1, 7)],
        )

    def test_signed_code_errors_keep_the_odd_part_of_a_gradient(self) -> None:
        """Differentiate each code before selecting its absolute worst value."""
        step = 1e-3
        positive = _linearity(_weighted(4 + step))
        negative = _linearity(_weighted(4 - step))
        slopes = {key: (positive[key] - negative[key]) / (2 * step) for key in positive}
        self.assertAlmostEqual(slopes["dnl_3_4"], 6 / 7, delta=1e-7)
        self.assertAlmostEqual(slopes["dnl_0_1"], -1 / 7, delta=1e-7)
        self.assertAlmostEqual(slopes["inl_3"], -3 / 7, delta=1e-7)
        self.assertAlmostEqual(slopes["inl_4"], 3 / 7, delta=1e-7)

    def test_a_reversed_transfer_cannot_report_valid_linearity(self) -> None:
        with self.assertRaisesRegex(ValueError, "positive"):
            _curve(4 - np.arange(8, dtype=float))


class CodeTransitionTest(unittest.TestCase):
    def test_error_is_signed_interpolated_and_uses_independent_final_dc(self) -> None:
        response = _transition([2, 0.2, 0, -0.2, 0], sample_s=(5e-10, 1.5e-09))
        errors = [value_in(e, "LSB") for e in response.error]
        self.assertAlmostEqual(errors[0], 0.1)
        self.assertAlmostEqual(errors[1], -0.1)
        self.assertAlmostEqual(value_in(response.absolute_error[1], "LSB"), 0.1)
        self.assertAlmostEqual(value_in(response.bias_kick, "V"), 0.01)
        self.assertAlmostEqual(
            value_in(response.residual_charge[0], "C"), 7.5e-16, delta=1e-28
        )
        self.assertFalse(response.HasField("settling"))
        persistent = _transition([2, 0.2, 0.1, 0.1], sample_s=(2e-09,), band_lsb=0.05)
        self.assertAlmostEqual(value_in(persistent.error[0], "LSB"), 0.1)
        self.assertEqual(value_in(persistent.settling, "s"), math.inf)

    def test_settling_waits_for_the_last_excursion_after_the_edges(self) -> None:
        response = _transition([2, 0.2, 0, 0.2, 0, 0], band_lsb=0.05)
        self.assertAlmostEqual(value_in(response.settling, "s"), 3e-9)
        self.assertEqual(
            value_in(_transition([2, 0, 0, 0], band_lsb=0.05).settling, "s"), 0
        )

    def test_invalid_times_and_bands_are_refused(self) -> None:
        for after in (-1e-9, 3e-9, math.nan, math.inf):
            with self.subTest(after=after):
                with self.assertRaisesRegex(ValueError, "observation window"):
                    _transition([2, 0, 0, 0], sample_s=(after,))
        for band in (0.0, -0.05, math.nan, math.inf):
            with self.subTest(band=band):
                with self.assertRaisesRegex(ValueError, "finite and positive"):
                    _transition([2, 0, 0, 0], band_lsb=band)


class BenchTest(unittest.TestCase):
    def test_transfer_simulates_each_codes_own_testbench(self) -> None:
        """An operating point of each code's testbench, in code order, which
        merging simulates in one session: they differ only in their
        controls' sources."""
        bench = _bench("gf180mcuD")
        level = bench.condition.vdd / 2
        simulations = bench._prepare_transfer(reference=bench.reference)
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

    def test_transition_simulates_its_fixture_and_the_final_code(self) -> None:
        """A transition's transient is its fixture's testbench, the outputs
        at half the supply by default, and its final operating point the
        after code's testbench into the same receiver; the call binds the
        bench's reference and supply."""
        bench = _bench("gf180mcuD")
        level = bench.condition.vdd / 2
        call = bench.transition(3, 4, skew_s=1e-10)
        self.assertEqual(call.kwargs["reference"], bench.reference)
        self.assertEqual(call.kwargs["supply"], bench.condition.vdd)
        transient, final = bench._prepare_transition(
            3, 4, skew_s=1e-10, reference=bench.reference, supply=bench.condition.vdd
        )
        self.assertEqual(
            transient.bench.package,
            bench.transition_testbench(3, 4, 1e-09, level, skew_s=1e-10).package,
        )
        self.assertEqual(
            final.bench.package,
            bench.testbench(4, level, receiver_resistance_ohms=100.0).package,
        )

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
                curve = _measure(bench, bench.transfer())
                outp, outn = np.array(curve.outp), np.array(curve.outn)
                self.assertTrue(np.all(np.diff(outp) > 0))
                self.assertTrue(np.all(np.diff(outn) < 0))
                total = outp + outn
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
                first = CurrentDacBench(bench.dut, first_sample, reference)
                sampled = _measure(first, first.transfer())
                another = prepare(
                    use(
                        CurrentDacBench(bench.dut, second_sample, reference),
                        CurrentDacBench.operating_point.call(0, condition.vdd / 2),
                    )
                ).operating_point(0, condition.vdd / 2)
                inputs = [value_in(v, "V") for v in sampled.input_voltage]
                self.assertLess(float(np.ptp(inputs)), 1e-8)
                self.assertGreater(
                    abs(inputs[0] - value_in(another.input_voltage, "V")), 1e-6
                )


class TransitionTest(unittest.TestCase):
    def test_transitions_converge(self) -> None:
        """A code's transition up and down settles to the operating points
        of its codes, alike at a finer step, on both PDKs."""
        for name in current_dac_parameters.PROCESSES:
            bench = _bench(name)
            condition, reference = bench.condition, bench.reference
            with self.subTest(pdk=name):
                # The error at 500 ns and at the window's end, 600 ns, and
                # the settling into 0.05 LSB.
                coarse = _measure(
                    bench,
                    bench.transition(3, 4, sample_s=(5e-07, 6e-07), band_lsb=0.05),
                )
                fine = _measure(
                    bench,
                    bench.transition(
                        3, 4, max_step_s=5e-11, sample_s=(5e-07, 6e-07), band_lsb=0.05
                    ),
                )
                falling = _measure(
                    bench,
                    bench.transition(4, 3, sample_s=(5e-07, 6e-07)),
                )
                loaded_points = {
                    code: _measure(
                        bench,
                        CurrentDacBench.operating_point.call(
                            code, condition.vdd / 2, receiver_resistance_ohms=100
                        ),
                    )
                    for code in (3, 4)
                }
                for response in (coarse, falling):
                    before, after = response.before_code, response.after_code
                    self.assertAlmostEqual(
                        float(response.differential[0]),
                        value_in(loaded_points[before].differential, "A"),
                        delta=1e-6 * reference,
                    )
                    self.assertAlmostEqual(
                        value_in(response.final_differential, "A"),
                        value_in(loaded_points[after].differential, "A"),
                        delta=1e-6 * reference,
                    )
                    self.assertLess(abs(value_in(response.error[1], "LSB")), 0.1)
                    self.assertAlmostEqual(float(response.time[-1]), 600e-9)
                self.assertGreater(
                    float(coarse.differential[-1] - coarse.differential[0]), 0
                )
                self.assertLess(
                    float(falling.differential[-1] - falling.differential[0]), 0
                )
                self.assertAlmostEqual(
                    value_in(coarse.error[0], "LSB"),
                    value_in(fine.error[0], "LSB"),
                    delta=0.005,
                )
                self.assertLessEqual(value_in(coarse.settling, "s"), 500e-9)
                self.assertLessEqual(value_in(fine.settling, "s"), 500e-9)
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
                peak_coarse = _measure(
                    bench,
                    bench.transition(
                        3, 4, observe_s=5e-08, max_step_s=2e-11, band_lsb=0.05
                    ),
                )
                peak_fine = _measure(
                    bench,
                    bench.transition(
                        3, 4, observe_s=5e-08, max_step_s=1e-11, band_lsb=0.05
                    ),
                )
                self.assertAlmostEqual(
                    value_in(peak_coarse.bias_kick, "V"),
                    value_in(peak_fine.bias_kick, "V"),
                    delta=max(1e-6, 0.01 * value_in(peak_fine.bias_kick, "V")),
                )
                self.assertAlmostEqual(
                    value_in(peak_coarse.settling, "s"),
                    value_in(peak_fine.settling, "s"),
                    delta=50e-12,
                )
                self.assertAlmostEqual(
                    value_in(peak_coarse.drive_energy, "J"),
                    value_in(peak_fine.drive_energy, "J"),
                    delta=0.02 * value_in(peak_fine.drive_energy, "J"),
                )
                # A second integration method guards against Gear merely
                # damping a real edge response. Compare at a refined step.
                trapezoidal = _measure(
                    bench,
                    bench.transition(
                        3,
                        4,
                        observe_s=50e-9,
                        max_step_s=10e-12,
                        method="trapezoidal",
                    ),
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
        coarse = _measure(
            bench,
            bench.transition(0, 7, sample_s=(5e-07,), band_lsb=0.05),
        )
        fine = _measure(
            bench,
            bench.transition(0, 7, max_step_s=5e-11, sample_s=(5e-07,), band_lsb=0.05),
        )
        for response in (coarse, fine):
            late = np.array(response.time) >= 500e-9
            self.assertGreater(int(np.count_nonzero(late)), 100)
            final = value_in(response.final_differential, "A")
            error_lsb = (np.array(response.differential)[late] - final) / (
                2 * bench.reference
            )
            self.assertLess(float(np.max(np.abs(error_lsb))), 0.05)
            self.assertLessEqual(value_in(response.settling, "s"), 500e-9)
        self.assertAlmostEqual(
            value_in(coarse.error[0], "LSB"),
            value_in(fine.error[0], "LSB"),
            delta=0.005,
        )


if __name__ == "__main__":
    sharded_unittest.main()
