# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests for unit conversions."""

from __future__ import annotations

import unittest
from fractions import Fraction

from google.protobuf import text_format

from ledare import units, units_pb2


class LengthTest(unittest.TestCase):
    def test_nanometers(self) -> None:
        self.assertEqual(units.length_nm(units.nm(150)), 150)

    def test_micrometers(self) -> None:
        self.assertEqual(units.length_nm(units.um(0.42)), 420)
        self.assertEqual(units.length_nm(units.um(1.26)), 1260)

    def test_fractional_nanometers_are_rejected(self) -> None:
        with self.assertRaises(ValueError):
            units.um(0.0001)

    def test_unset_is_rejected(self) -> None:
        with self.assertRaises(ValueError):
            units.length_nm(units_pb2.Length())

    def test_meters_are_the_nearest_double(self) -> None:
        # The double that the literal in meters gives, which dividing the
        # nanometers by 1e9 gives and multiplying them by 1e-9 misses for
        # 37.575 um, as a layout's size is converted (nm_to_m).
        self.assertEqual(units.nm_to_m(37575), 37.575e-6)
        self.assertNotEqual(37575 * 1e-9, 37.575e-6)
        self.assertEqual(units.nm_to_m(57580), 57.58e-6)
        self.assertEqual(units.nm_to_m(150), 150e-9)


class RatioTest(unittest.TestCase):
    def test_a_ratio_is_an_exact_fraction(self) -> None:
        ratio = text_format.Parse("numerator: 3 denominator: 8", units_pb2.Ratio())
        self.assertEqual(units.fraction(ratio), Fraction(3, 8))
        self.assertEqual(
            units.fraction(units_pb2.Ratio(numerator=2, denominator=4)), Fraction(1, 2)
        )

    def test_a_ratio_has_a_positive_denominator(self) -> None:
        for denominator in (0, -2):
            with self.subTest(denominator=denominator), self.assertRaises(ValueError):
                units.fraction(units_pb2.Ratio(numerator=1, denominator=denominator))
        with self.assertRaises(ValueError):
            units.fraction(units_pb2.Ratio())


class MessagesTest(unittest.TestCase):
    def test_only_exact_sizes_are_left(self) -> None:
        """A figure that a spec compares is a quantity (ledare.Quantity);
        units.proto keeps the exact sizes that layout code reads alone."""
        self.assertEqual(
            set(units_pb2.DESCRIPTOR.message_types_by_name), {"Length", "Ratio"}
        )


if __name__ == "__main__":
    unittest.main()
