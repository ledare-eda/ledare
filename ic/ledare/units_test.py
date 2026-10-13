"""Tests for unit conversions."""

from __future__ import annotations

import unittest

from ic.ledare import units
from ic.ledare.proto import units_pb2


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


if __name__ == "__main__":
    unittest.main()
