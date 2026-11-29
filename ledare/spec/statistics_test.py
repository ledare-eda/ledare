# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of spec.py's statistics of Monte Carlo samples, `sigma` and `mean`,
each an `Estimate` with its bounds at `CONFIDENCE`: the chi-square's and
Student's t's bounds, the arithmetic that carries them, and the unit that a
statistic of quantities is in as it scales, shifts and divides. How a limit
holds a statistic is the expectation core's, which its own tests hold
(ledare/spec/limits_tests.rs, several_tests.rs), and the runner's."""

from __future__ import annotations

import math
import unittest

from ledare.quantity.quantity import Quantity, QuantityError
from ledare.spec.spec import CONFIDENCE, Estimate, mean, sigma


def _q(value: float, unit: str) -> Quantity:
    return Quantity(value=value, unit=unit)


def _v(value: float) -> Quantity:
    """`value` volts, the unit of the tests' plain figures."""
    return Quantity(value=value, unit="V")


_NUMBERS = [0.1 + x for x in (-1.0, -1.0, 0.0, 1.0, 1.0)]
_SAMPLES = [_v(x) for x in _NUMBERS]
_GAINS = [_q(100 * (1 + 0.01 * ((k % 5) - 2)), "V/V") for k in range(50)]


class EstimateTest(unittest.TestCase):
    def test_sigma_is_bounded_by_the_chi_square_distribution(self) -> None:
        """With n samples, the 95 % one-sided bounds of a standard deviation
        are s sqrt((n - 1) / q), q the chi-square's 95th and 5th
        percentiles of n - 1 degrees: of 5 samples, 9.488 and 0.7107."""
        estimate = sigma(_SAMPLES)
        self.assertEqual(CONFIDENCE, 0.95)
        self.assertAlmostEqual(estimate.estimate, 1.0)
        self.assertEqual(estimate.samples, 5)
        self.assertAlmostEqual(estimate.lower, math.sqrt(4 / 9.487729), places=5)
        self.assertAlmostEqual(estimate.upper, math.sqrt(4 / 0.710723), places=5)
        # Of 50 samples, the upper bound is a fifth above the estimate.
        fifty = sigma([_v((-1) ** k * (1 + k % 3)) for k in range(50)])
        self.assertAlmostEqual(fifty.upper / fifty.estimate, 1.2017, places=4)

    def test_mean_is_bounded_by_students_t(self) -> None:
        """Of 5 samples, t's 95th percentile of 4 degrees is 2.132."""
        estimate = mean(_SAMPLES)
        self.assertAlmostEqual(estimate.estimate, 0.1)
        half = 2.131847 / math.sqrt(5)
        self.assertAlmostEqual(estimate.lower, 0.1 - half, places=5)
        self.assertAlmostEqual(estimate.upper, 0.1 + half, places=5)

    def test_arithmetic_carries_the_bounds(self) -> None:
        estimate = Estimate(estimate=1.0, lower=0.8, upper=1.3, samples=10, unit="V")

        def bounds(e: Estimate) -> tuple[float, float, float]:
            return (round(e.lower, 9), round(e.estimate, 9), round(e.upper, 9))

        self.assertEqual(bounds(3 * estimate), (2.4, 3.0, 3.9))
        self.assertEqual((3 * estimate).samples, 10)
        self.assertEqual(bounds(estimate / 2), (0.4, 0.5, 0.65))
        self.assertEqual(bounds(-estimate), (-1.3, -1.0, -0.8))
        self.assertEqual(bounds(estimate - _v(1)), (-0.2, 0.0, 0.3))
        # |x| of an interval about 0 is at most its larger end's size.
        self.assertEqual(bounds(abs(estimate - _v(1))), (0.0, 0.0, 0.3))
        self.assertEqual(abs(-estimate), estimate)

    def test_too_few_samples(self) -> None:
        for values in ([], [_v(1.0)]):
            with self.subTest(values=values), self.assertRaises(ValueError):
                sigma(values)


class QuantityStatisticsTest(unittest.TestCase):
    """A statistic of quantities is of their values in one unit, the
    normative unit unless the spec names another, and keeps its unit as it
    scales, shifts and takes its absolute value."""

    def test_samples_are_in_their_normative_unit(self) -> None:
        offsets = [_q(x, "mV") for x in _NUMBERS[:3]] + [
            _q(x / 1e3, "V") for x in _NUMBERS[3:]
        ]
        spread = sigma(offsets)
        self.assertEqual((spread.unit, spread.difference), ("V", True))
        self.assertAlmostEqual(spread.estimate, 1e-3)
        centre = mean(offsets)
        self.assertEqual((centre.unit, centre.difference), ("V", False))
        self.assertAlmostEqual(centre.estimate, 0.1e-3)
        # Or in the unit that the spec names.
        self.assertAlmostEqual(sigma(offsets, unit="uV").estimate, 1e3)
        self.assertEqual(sigma(offsets, unit="uV").unit, "uV")

    def test_a_mean_of_levels_isnt_the_level_of_their_mean(self) -> None:
        linear = mean(_GAINS)
        levels = mean(_GAINS, unit="dB")
        self.assertEqual((linear.unit, levels.unit), ("V/V", "dB"))
        self.assertAlmostEqual(linear.estimate, 100.0)
        self.assertLess(levels.estimate, 20 * math.log10(linear.estimate))
        # The spread of gains in dB is the spread of their levels, a
        # difference in dB, held to a limit in dB alone.
        spread = sigma(_GAINS, unit="dB")
        self.assertEqual((spread.unit, spread.difference), ("dB", True))
        # Samples in dB alone establish no normative unit: the spec names
        # one. Those that establish one do, whatever their order.
        with self.assertRaisesRegex(
            QuantityError, r"^sigma: samples in dB establish no normative unit; "
        ):
            sigma([_q(40, "dB"), _q(41, "dB")])
        for samples in (
            [_q(100, "V/V"), _q(40, "dB"), _q(10, "V/V")],
            [_q(40, "dB"), _q(100, "V/V"), _q(10, "V/V")],
        ):
            with self.subTest(samples[0].unit):
                self.assertEqual(mean(samples).unit, "V/V")
                self.assertAlmostEqual(mean(samples).estimate, 70.0)
        with self.assertRaisesRegex(
            QuantityError, r"^mean: samples in V, A disagree on their normative unit"
        ):
            mean([_q(1, "V"), _q(1, "A")])

    def test_an_estimate_of_a_number_states_its_unit_before_dividing(self) -> None:
        """An estimate of a number, as a statistic divided by a quantity
        is, has no unit to convert, so it divides by a quantity only once
        the spec states its unit: a 3-sigma offset of 0.0015 V over 1 mV is
        1.5, not 0.0015; then a divisor in dB, a level, is refused as it is
        of any estimate."""
        offset = Estimate(estimate=0.0015, lower=0.001, upper=0.002, samples=50)
        with self.assertRaisesRegex(
            TypeError, r"^an estimate of a number divides by a number: .*\.stated"
        ):
            offset / _q(1, "mV")
        self.assertAlmostEqual((offset.stated("V") / _q(1, "mV")).estimate, 1.5)
        gain = Estimate(estimate=100, lower=90, upper=110, samples=50)
        with self.assertRaisesRegex(ValueError, "has no ratio to a quantity in dB"):
            gain.stated("V/V") / _q(40, "dB")

    def test_a_spread_stated_in_a_unit_is_a_difference_of_it(self) -> None:
        """A spread of a number, as a spread divided by a quantity is,
        stated in dB is a difference of levels, held to a limit in dB
        alone, never converted as a level; one stated in degC or dBm is
        refused, as its differences are in K or dB."""
        spread = 3 * sigma(_SAMPLES) / _v(1)
        self.assertEqual((spread.unit, spread.spread), ("", True))
        stated = spread.stated("dB")
        self.assertEqual((stated.unit, stated.difference), ("dB", True))
        for unit, difference in (("degC", "K"), ("dBm", "dB")):
            with (
                self.subTest(unit),
                self.assertRaisesRegex(
                    ValueError,
                    rf"^a spread is a difference, whose unit is {difference}",
                ),
            ):
                spread.stated(unit)
        self.assertFalse((mean(_SAMPLES) / _v(1)).stated("dB").difference)

    def test_a_difference_shifts_and_divides_by_a_difference(self) -> None:
        """A spread of levels, a difference in dB, shifts by a difference in
        dB alone and divides by one, never by a gain in V/V, which as a
        level would be 40 dB; a mean of levels less a gain is a
        difference."""
        spread = sigma(_GAINS, unit="dB")
        for name, operation in (
            ("plus a gain", lambda: spread + _q(100, "V/V")),
            ("less a gain", lambda: spread - _q(100, "V/V")),
        ):
            with (
                self.subTest(name),
                self.assertRaisesRegex(
                    ValueError,
                    r"^an estimate in dB, a difference, shifts by a difference of "
                    r"its unit, in dB, not",
                ),
            ):
                operation()
        for divisor in (_q(100, "V/V"), _q(10, "dBm")):
            with (
                self.subTest(divisor.unit),
                self.assertRaisesRegex(
                    ValueError,
                    r"^an estimate that is a difference, in dB, divides by a "
                    rf"difference of its unit, not by a value in {divisor.unit}$",
                ),
            ):
                spread / divisor
        self.assertEqual((spread + _q(1, "dB")).unit, "dB")
        self.assertAlmostEqual((spread / _q(2, "dB")).estimate, spread.estimate / 2)
        levels = mean(_GAINS, unit="dB")
        drop = levels - _q(100, "V/V")
        self.assertEqual((drop.unit, drop.difference), ("dB", True))
        self.assertAlmostEqual(drop.estimate, levels.estimate - 40)
        with self.assertRaisesRegex(ValueError, "not by a value in V/V"):
            levels + _q(100, "V/V")
        with self.assertRaisesRegex(ValueError, "has no ratio to a quantity in dB"):
            levels / _q(40, "dB")
        # A level less a value of its level is a difference, which shifts by
        # differences alone; a level takes no scale nor absolute value.
        tilt = mean([_q(40, "dB"), _q(41, "dB")], unit="dB") - _q(40, "dB")
        self.assertEqual((tilt.unit, tilt.difference), ("dB", True))
        self.assertAlmostEqual(tilt.estimate, 0.5)
        self.assertEqual((2 * tilt).unit, "dB")
        with self.assertRaisesRegex(ValueError, "not by a value in V/V$"):
            tilt + _q(100, "V/V")
        for name, operation in (
            ("scale", lambda: 2 * mean([_q(40, "dB"), _q(41, "dB")], unit="dB")),
            (
                "absolute value",
                lambda: abs(mean([_q(40, "dB"), _q(41, "dB")], unit="dB")),
            ),
        ):
            with (
                self.subTest(name),
                self.assertRaisesRegex(
                    ValueError, rf"^an estimate in dB, a level, takes no {name}"
                ),
            ):
                operation()
        # A spread in a linear unit divides by a linear quantity.
        self.assertAlmostEqual(
            (sigma([_q(x, "mV") for x in _NUMBERS]) / _q(1, "mV")).estimate, 1.0
        )

    def test_temperatures_spread_in_kelvin(self) -> None:
        temperatures = [_q(25 + x, "degC") for x in _NUMBERS]
        self.assertEqual(sigma(temperatures).unit, "K")
        centre = mean(temperatures)
        self.assertEqual(centre.unit, "degC")
        for name, operation in (
            ("scale", lambda: 3 * centre),
            ("absolute value", lambda: abs(centre)),
        ):
            with (
                self.subTest(name),
                self.assertRaisesRegex(
                    ValueError, rf"an estimate in degC, .* takes no {name}"
                ),
            ):
                operation()
        # Less a temperature, a difference, in K; shifted by one, in degC.
        drift = abs(centre - _q(25, "degC"))
        self.assertEqual((drift.unit, drift.difference), ("K", True))
        self.assertAlmostEqual(drift.estimate, 0.1)
        self.assertEqual((centre + _q(1, "K")).unit, "degC")
        with self.assertRaisesRegex(
            ValueError,
            r"shifts by a difference of its unit, in K, .* not by a value in degC$",
        ):
            centre + _q(1, "degC")

    def test_an_estimate_keeps_its_unit(self) -> None:
        offsets = [_q(x, "mV") for x in _NUMBERS]
        spread = sigma(offsets)
        self.assertEqual((3 * spread).unit, "V")
        self.assertEqual((spread / 2).unit, "V")
        self.assertEqual(abs(mean(offsets)).unit, "V")
        shifted = mean(offsets) + _q(1, "mV")
        self.assertEqual(shifted.unit, "V")
        self.assertAlmostEqual(shifted.estimate, 1.1e-3)
        self.assertFalse(shifted.spread)
        self.assertEqual((mean(offsets) - _q(1, "mV")).unit, "V")
        with self.assertRaisesRegex(TypeError, "shifts by a quantity, not by a number"):
            mean(offsets) + 1.0
        with self.assertRaisesRegex(
            ValueError,
            r"^an estimate in V shifts by a difference of its unit, in V, not by a "
            r"value in A$",
        ):
            mean(offsets) + _q(1, "A")
        # Divided by a quantity, an estimate of a number, whose unit the
        # spec states.
        relative = 3 * spread / _q(10, "mV")
        self.assertEqual(relative.unit, "")
        self.assertAlmostEqual(relative.estimate, 0.3)
        stated = relative.stated("1")
        self.assertEqual(stated.unit, "1")
        self.assertTrue(stated.spread)
        with self.assertRaisesRegex(ValueError, "an estimate in V has its unit"):
            spread.stated("mV")
        with self.assertRaisesRegex(
            TypeError, "an estimate of a number shifts by a number"
        ):
            relative + _q(1, "V")
        with self.assertRaisesRegex(
            TypeError, "^sigma: the samples are quantities, not a number"
        ):
            sigma([_q(1, "V"), 2.0, 3.0])  # ty: ignore[invalid-argument-type]


if __name__ == "__main__":
    unittest.main()
