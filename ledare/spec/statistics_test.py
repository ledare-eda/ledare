# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of spec.py's statistics of Monte Carlo samples, `sigma` and `mean`,
each an `Estimate` with its bounds at `CONFIDENCE`: the chi-square's and
Student's t's bounds, the arithmetic that carries them, and the unit that a
statistic of quantities is in as it scales, shifts, multiplies, divides and
converts. How a limit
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
        self.assertEqual(bounds(estimate * _q(2, "A")), (1.6, 2.0, 2.6))
        self.assertEqual(bounds(estimate - _v(1)), (-0.2, 0.0, 0.3))
        # |x| of an interval about 0 is at most its larger end's size.
        self.assertEqual(bounds(abs(estimate - _v(1))), (0.0, 0.0, 0.3))
        self.assertEqual(abs(-estimate), estimate)

    def test_too_few_samples(self) -> None:
        for values in ([], [_v(1.0)]):
            with self.subTest(values=values), self.assertRaises(ValueError):
                sigma(values)


class QuantityStatisticsTest(unittest.TestCase):
    """A statistic of quantities is of their values in one unit, their
    normative unit, and keeps its unit as it scales, shifts and takes its
    absolute value. It takes no samples in dB, nor levels, which compose by
    ratio, where `mean` and `sigma` are the arithmetic mean and the standard
    deviation."""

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
        with self.assertRaisesRegex(
            QuantityError, r"^mean: samples in V, A disagree on their normative unit"
        ):
            mean([_q(1, "V"), _q(1, "A")])

    def test_samples_in_db_or_of_levels_are_refused(self) -> None:
        """Each refusal says what to write: of samples in dB, the geometric
        statistic or the statistic of their ratios; of levels, the
        statistic of their linear values or the geometric one."""
        decibels = [_q(40, "dB"), _q(41, "dB")]
        levels = [_q(-10, "dBm"), _q(-11, "dBm")]
        for statistic, samples, words in (
            (mean, decibels, r"geometric_mean\(x\) the mean of their dB"),
            (
                mean,
                decibels,
                r"mean\(amplitude_ratio\(x\)\) or mean\(power_ratio\(x\)\) is the mean",
            ),
            (sigma, decibels, r"geometric_sigma\(x\) the spread of their dB"),
            (mean, levels, r"mean\(to\(x, \"W\"\)\) is the mean of their values in W"),
            (sigma, levels, r"sigma\(to\(x, \"W\"\)\) is the spread of their values"),
        ):
            with (
                self.subTest(statistic=statistic.__name__, unit=samples[0].unit),
                self.assertRaisesRegex(ValueError, words),
            ):
                statistic(samples)
        # One sample in dB among gains in V/V is refused alike.
        with self.assertRaisesRegex(ValueError, "samples in dB are ratios"):
            mean([_q(100, "V/V"), _q(40, "dB"), _q(10, "V/V")])

    def test_a_quotient_by_a_quantity_keeps_its_units(self) -> None:
        """A statistic over a quantity is in the quotient of their units,
        so that a sense resistor's current, three sigma of 30 uV over its
        resistance, is 3 mA whether the resistance is written 0.01 ohm or
        10 mohm; over a quantity of its own dimension, their ratio, in 1;
        and over a value in dB, nothing."""
        drops = Estimate(
            estimate=30e-6, lower=25e-6, upper=36e-6, samples=50, spread=True, unit="V"
        )
        for resistance in (_q(0.01, "ohm"), _q(10, "mohm")):
            with self.subTest(resistance=resistance.unit):
                current = (drops / resistance).to("A")
                self.assertEqual(current.unit, "A")
                self.assertAlmostEqual(current.estimate, 3e-3, places=15)
        self.assertEqual((drops / _q(10, "mohm")).unit, "V/mohm")
        ratio = drops / _q(1, "mV")
        self.assertEqual(ratio.unit, "1")
        self.assertAlmostEqual(ratio.estimate, 0.03)
        gain = Estimate(estimate=100, lower=90, upper=110, samples=50, unit="V/V")
        with self.assertRaisesRegex(ValueError, "takes no quotient by a value in dB"):
            gain / _q(40, "dB")

    def test_to_converts_a_statistic_as_a_quantity(self) -> None:
        """A spread of ratios of 0.03 is 3 %, still a spread and a
        difference; a unit of another dimension raises, and one in dB or a
        level, as a statistic is linear."""
        spread = 3 * sigma(_SAMPLES) / _v(100)
        self.assertEqual((spread.unit, spread.spread), ("1", True))
        percent = spread.to("%")
        self.assertEqual((percent.unit, percent.difference), ("%", True))
        self.assertAlmostEqual(percent.estimate, 3.0)
        with self.assertRaisesRegex(QuantityError, "they are of different dimensions"):
            spread.to("V")
        for unit in ("dB", "dBm"):
            with (
                self.subTest(unit),
                self.assertRaisesRegex(
                    ValueError, rf"^a statistic is linear, .* as {unit}:"
                ),
            ):
                spread.to(unit)
        # A number shifts it as the quantity that it is in 1: the relative
        # error of a ratio in %, the ratio less 100 %.
        error = (mean(_SAMPLES) / _v(0.1)).to("%") - 1
        self.assertEqual(error.unit, "%")
        self.assertAlmostEqual(error.estimate, 0.0)

    def test_a_spread_is_never_negated(self) -> None:
        """Its negation, and a negative number or quantity that scales,
        multiplies or divides it, raise naming abs(...); of its size, it is
        a spread."""
        spread = sigma(_SAMPLES)
        for name, operation in (
            ("negation", lambda: -spread),
            ("scale", lambda: -3 * spread),
            ("quotient by a number", lambda: spread / -2),
            ("product", lambda: spread * _q(-2, "V/V")),
            ("quotient", lambda: spread / _q(-1, "mA")),
        ):
            with (
                self.subTest(name),
                self.assertRaisesRegex(
                    ValueError, r"^a spread is never negated: .* abs\(\.\.\.\)$"
                ),
            ):
                operation()
        self.assertTrue((spread / abs(-2)).spread)
        self.assertEqual((-mean(_SAMPLES)).unit, "V")

    def test_a_statistic_that_isnt_finite_raises(self) -> None:
        """A NaN never counts as a pass: a product, a quotient, a
        conversion or a number's shift that gives a statistic whose
        estimate or a bound isn't finite raises, as no limit holds one."""
        spread = sigma(_SAMPLES)
        ratio = mean(_GAINS) / _q(100, "V/V")
        nan = Estimate(estimate=math.nan, lower=0.5, upper=2.0, samples=5, unit="1")
        for name, operation in (
            ("product", lambda: spread * _q(1e308, "A")),
            ("quotient", lambda: spread / _q(1e-308, "ohm")),
            ("conversion", lambda: (spread * _q(1e300, "1")).to("nV")),
            ("conversion of a NaN", lambda: nan.to("%")),
            ("shift", lambda: ratio + 1e308 * 2),
            ("shift of a NaN", lambda: nan - 1),
        ):
            with (
                self.subTest(name),
                self.assertRaisesRegex(ValueError, "which isn't finite"),
            ):
                operation()

    def test_an_estimate_takes_no_value_in_db(self) -> None:
        """A statistic of gains in V/V, which is in their normative unit, 1,
        as like units cancel, shifts by no value in dB and divides by none,
        which share no arithmetic with a linear value; an estimate made by
        hand in dB, which no statistic gives, takes no arithmetic."""
        spread = sigma(_GAINS)
        with self.assertRaisesRegex(
            ValueError,
            r"^an estimate in 1, a difference, shifts by a difference of its unit, "
            r"in 1, not by a value in dB$",
        ):
            spread + _q(1, "dB")
        with self.assertRaisesRegex(ValueError, "takes no quotient by a value in dB"):
            mean(_GAINS) / _q(40, "dB")
        by_hand = Estimate(estimate=40, lower=39, upper=41, samples=50, unit="dB")
        for name, operation in (
            ("scale", lambda: 2 * by_hand),
            ("absolute value", lambda: abs(by_hand)),
            ("shift", lambda: by_hand - _q(40, "dB")),
        ):
            with (
                self.subTest(name),
                self.assertRaisesRegex(
                    ValueError, r"^an estimate in dB, .* is no statistic's"
                ),
            ):
                operation()
        # A spread in a linear unit divides by a linear quantity, of its
        # dimension their ratio.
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
            ("product with a quantity", lambda: centre * _q(2, "1/K")),
            ("quotient by a quantity", lambda: centre / _q(2, "K")),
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
        self.assertEqual((spread * _q(2, "A")).unit, "V*A")
        with self.assertRaisesRegex(
            ValueError,
            r"^an estimate in V shifts by a difference of its unit, in V, not by a "
            r"value in A$",
        ):
            mean(offsets) + _q(1, "A")
        # Divided by a quantity of its dimension, their ratio, in 1, a
        # spread still; converted, in its own dimension.
        relative = 3 * spread / _q(10, "mV")
        self.assertEqual((relative.unit, relative.spread), ("1", True))
        self.assertAlmostEqual(relative.estimate, 0.3)
        self.assertAlmostEqual(spread.to("mV").estimate, 1.0)
        with self.assertRaisesRegex(
            ValueError, "an estimate in 1, a difference, shifts by a difference"
        ):
            relative + _q(1, "V")
        with self.assertRaisesRegex(
            TypeError, "^sigma: the samples are quantities, not a number"
        ):
            sigma([_q(1, "V"), 2.0, 3.0])  # ty: ignore[invalid-argument-type]


if __name__ == "__main__":
    unittest.main()
