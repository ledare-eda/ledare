# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The expectation core's statistics in Rust, ledare.spec._expectations
(expectations_extension.rs), imported as spec.py imports it: a sample
crosses as `ledare.Quantity`'s bytes and an estimate as the crate's value,
read field by field; its errors are ValueErrors, TypeErrors and
ZeroDivisionErrors in the crate's words, or of a quantity the caller's own
class; the gradients at which a spec's `gradients(...)` measures are the
crate's; and it is a library of its own, apart from the layout's core, the
quantities' extension and the reports'. expectations_rust_test tests what
the crate computes, and statistics_test the Python over it."""

import sys
import unittest

from ledare.quantity import quantity_pb2
from ledare.spec import _expectations


class _QuantityError(ValueError):
    """The caller's error of a quantity, as quantity.py's `QuantityError`,
    which this test doesn't import, so as not to import its extension."""


def _q(value: float, unit: str) -> bytes:
    return quantity_pb2.Quantity(value=value, unit=unit).SerializeToString()


class ExpectationsExtensionTest(unittest.TestCase):
    def test_the_module_is_the_extension(self) -> None:
        self.assertTrue(_expectations.__file__.endswith("ledare/spec/_expectations.so"))

    def test_it_is_apart_from_the_other_extensions(self) -> None:
        self.assertNotIn("ledare.layout._core", sys.modules)
        self.assertNotIn("ledare.quantity._quantity", sys.modules)
        self.assertNotIn("ledare.spec._reports", sys.modules)


def _estimate(unit: str = "V", spread: bool = False) -> _expectations.Estimate:
    return _expectations.Estimate(
        1.0, 0.8, 1.3, 10, 0.95, spread, unit, spread, _QuantityError
    )


class StatisticsExtensionTest(unittest.TestCase):
    """Statistics of Monte Carlo samples and their arithmetic: samples
    cross as `ledare.Quantity`'s bytes, an estimate as the crate's value,
    read field by field; and its errors are spec.py's classes, or of a
    quantity the caller's, which the estimate passes on."""

    def test_an_estimate_is_read_field_by_field(self) -> None:
        estimate = _estimate(spread=True)
        self.assertEqual(
            (estimate.estimate, estimate.lower, estimate.upper, estimate.samples),
            (1.0, 0.8, 1.3, 10),
        )
        self.assertEqual(
            (estimate.confidence, estimate.unit, estimate.spread, estimate.difference),
            (0.95, "V", True, True),
        )
        scaled = _estimate().scaled(-2.0)
        self.assertEqual((scaled.lower, scaled.upper), (1.3 * -2.0, 0.8 * -2.0))
        self.assertEqual(_estimate().negated().estimate, -1.0)
        self.assertEqual(_estimate().over(4.0).estimate, 0.25)

    def test_a_quantity_crosses_as_its_bytes(self) -> None:
        shifted = _estimate().minus(_q(100, "mV"))
        self.assertEqual((shifted.unit, shifted.spread), ("V", False))
        divided = _estimate().divided(_q(2, "V"))
        self.assertEqual((divided.unit, divided.estimate), ("1", 0.5))
        self.assertEqual(divided.converted("%").unit, "%")
        self.assertEqual(_estimate().divided(_q(2, "A")).unit, "V/A")
        self.assertEqual(_estimate().multiplied(_q(2, "A")).unit, "V*A")
        self.assertEqual(_estimate("1").plus_number(1.0).estimate, 2.0)

    def test_its_errors_are_spec_pys_and_the_callers(self) -> None:
        with self.assertRaisesRegex(
            TypeError, "^an estimate in V shifts by a quantity"
        ):
            _estimate().plus_number(1.0)
        with self.assertRaisesRegex(
            ValueError, "^an estimate in degC, an absolute temperature, takes no"
        ):
            _estimate("degC").scaled(2.0)
        with self.assertRaisesRegex(
            ValueError, "^an estimate in dB, .* is no statistic's"
        ):
            _estimate("dB").scaled(2.0)
        with self.assertRaisesRegex(ZeroDivisionError, "^float division by zero$"):
            _estimate().divided(_q(0, "V"))
        with self.assertRaisesRegex(
            ValueError, r"^a spread is never negated: .* abs\(\.\.\.\)$"
        ):
            _estimate(spread=True).divided(_q(-1, "mA"))
        # Of a unit, the caller's error, which an estimate's arithmetic
        # passes on to the estimates that it makes.
        with self.assertRaises(_QuantityError):
            _estimate().converted("furlong")
        with self.assertRaises(_QuantityError):
            _estimate().scaled(2.0).converted("A")

    def test_samples_cross_as_quantities_bytes(self) -> None:
        samples = [_q(1, "mV"), _q(2, "mV"), _q(0.003, "V")]
        values, unit = _expectations.samples(samples, "sigma", _QuantityError)
        self.assertEqual(unit, "V")
        self.assertEqual(len(values), 3)
        spread = _expectations.sigma(samples, _QuantityError)
        self.assertEqual((spread.unit, spread.samples), ("V", 3))
        self.assertTrue(spread.spread and spread.difference)
        average = _expectations.mean(samples, _QuantityError)
        self.assertAlmostEqual(average.estimate, 2e-3)
        with self.assertRaisesRegex(
            ValueError, r"^sigma\(\.\.\.\) is the standard deviation"
        ):
            _expectations.sigma([_q(1, "dB"), _q(2, "dB")], _QuantityError)
        with self.assertRaisesRegex(
            ValueError, r"needs at least two values, got \(1,\)"
        ):
            _expectations.mean(samples[:1], _QuantityError)

    def test_the_quantiles_are_of_the_crates_confidence(self) -> None:
        self.assertEqual(_expectations.CONFIDENCE, 0.95)
        self.assertEqual(_expectations.MOST_SAMPLES, 10_000)
        self.assertIsNone(_expectations.quantiles(0))
        high, low, t = _expectations.quantiles(4) or (0.0, 0.0, 0.0)
        self.assertTrue(low < 4 < high)
        self.assertAlmostEqual(t, 2.131847, places=6)


class GradientsExtensionTest(unittest.TestCase):
    def test_the_gradients_are_the_crates(self) -> None:
        self.assertEqual(
            (_expectations.THRESHOLD_GRADIENT, _expectations.CURRENT_FACTOR_GRADIENT),
            (10.0, 10.0),
        )


if __name__ == "__main__":
    unittest.main()
