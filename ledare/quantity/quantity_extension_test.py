# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Quantities' units in Rust, ledare.quantity._quantity
(quantity_extension.rs), imported as quantity.py imports it: values cross it
both ways, its errors are ValueErrors with the crate's words, and it is a
library of its own, apart from the layout's core. quantity_rust_test tests
what the crate computes, and quantity_test the Python API over it."""

import math
import sys
import unittest

from ledare.quantity import _quantity


class QuantityExtensionTest(unittest.TestCase):
    def test_the_module_is_the_extension(self) -> None:
        self.assertTrue(_quantity.__file__.endswith("ledare/quantity/_quantity.so"))

    def test_it_is_apart_from_the_layouts_core(self) -> None:
        self.assertNotIn("ledare.layout._core", sys.modules)

    def test_values_cross_both_ways(self) -> None:
        self.assertEqual(_quantity.convert(37575, "nm", "um"), 37.575)
        self.assertEqual(_quantity.convert(100.0, "V", "dBV"), 40.0)
        self.assertEqual(_quantity.convert(0.0, "W", "dBm"), -math.inf)
        self.assertTrue(math.isnan(_quantity.convert(math.nan, "V", "mV")))
        self.assertIs(_quantity.same_dimension("dBm", "W"), True)
        self.assertIs(_quantity.same_dimension("dB", "V/V"), False)
        self.assertIs(_quantity.has_true_zero("dBm"), False)
        self.assertEqual(_quantity.difference_unit("degC"), "K")
        self.assertEqual(_quantity.normative("mV/Hz^(1/2)"), "V/Hz^(1/2)")
        self.assertEqual(_quantity.product("V", "A"), "V*A")
        self.assertEqual(_quantity.quotient("V/V", "%/mm"), "(V/V)/(%/mm)")
        self.assertEqual(_quantity.any_dimension(), "any")
        self.assertIsNone(_quantity.check_unit("Hz^(1/2)"))
        self.assertIsNone(_quantity.check_dimension("V/V"))
        self.assertIsNone(_quantity.check_dimension("dBm"))
        self.assertIsNone(_quantity.of_dimension("mV/V", "V/V"))
        self.assertIsNone(_quantity.of_dimension("dBW", "dBm"))

    def test_errors_are_value_errors_in_the_crates_words(self) -> None:
        with self.assertRaisesRegex(
            ValueError, r'^"LSB" doesn\'t convert to "A": they are of different'
        ):
            _quantity.convert(0.5, "LSB", "A")
        with self.assertRaisesRegex(ValueError, "a level is of a magnitude"):
            _quantity.convert(-1.0, "V", "dBV")
        with self.assertRaisesRegex(ValueError, "converts to no linear unit"):
            _quantity.convert(100.0, "V/V", "dB")
        with self.assertRaisesRegex(ValueError, r'^unit "V/A/s": at column 4'):
            _quantity.check_unit("V/A/s")
        with self.assertRaisesRegex(ValueError, r'^unit "volt": '):
            _quantity.check_dimension("volt")
        with self.assertRaisesRegex(ValueError, "no unit of dimension"):
            _quantity.of_dimension("1", "V/V")
        with self.assertRaisesRegex(ValueError, "takes linear units"):
            _quantity.of_dimension("dB", "V/V")
        with self.assertRaisesRegex(ValueError, "no normative unit"):
            _quantity.normative("dB")

    def test_no_unit_aborts_or_stalls(self) -> None:
        """What the parser and the conversions bound: a unit raises, never
        panics, however deep or large."""
        with self.assertRaisesRegex(ValueError, "at most 100 characters"):
            _quantity.check_unit("(" * 5000 + "V" + ")" * 5000)
        with self.assertRaisesRegex(ValueError, "past range"):
            _quantity.check_unit("((((Qm^99)^99)^99)^99)^99")
        self.assertEqual(_quantity.convert(1e308, "W", "dBm"), 3110.0)
        self.assertEqual(_quantity.convert(3090, "dBm", "W"), 1e306)
        self.assertEqual(_quantity.convert(1, "Qm", "qm"), 1e60)
        with self.assertRaisesRegex(ValueError, "magnitude"):
            _quantity.convert(-5e-324, "uV", "dBV")

    def test_a_unit_is_a_str(self) -> None:
        with self.assertRaises(TypeError):
            _quantity.convert(1.0, b"V", "mV")  # ty: ignore[invalid-argument-type]


if __name__ == "__main__":
    unittest.main()
