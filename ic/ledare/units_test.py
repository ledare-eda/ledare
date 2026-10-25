"""Tests for unit conversions."""

from __future__ import annotations

import unittest

from ic.ledare import units, units_pb2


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
        with self.assertRaises(ValueError):
            units.length_m(units_pb2.Length())

    def test_meters_are_the_nearest_double(self) -> None:
        # The double that the literal in meters gives, which dividing the
        # nanometers by 1e9 gives and multiplying them by 1e-9 misses for
        # 37.575 um; a layout's size is converted alike (nm_to_m).
        self.assertEqual(units.length_m(units.um(37.575)), 37.575e-6)
        self.assertEqual(units.nm_to_m(37575), 37.575e-6)
        self.assertNotEqual(37575 * 1e-9, 37.575e-6)
        self.assertEqual(units.length_m(units.um(57.58)), 57.58e-6)
        self.assertEqual(units.length_m(units.nm(150)), 150e-9)


if __name__ == "__main__":
    unittest.main()
