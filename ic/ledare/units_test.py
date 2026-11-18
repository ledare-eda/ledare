"""Tests for unit conversions."""

from __future__ import annotations

import unittest
from fractions import Fraction

from google.protobuf import text_format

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


class QuantityTest(unittest.TestCase):
    def test_a_unit_message_holds_a_value_in_its_unit(self) -> None:
        for message, expected in (
            (units_pb2.Voltage(volts=0.9), (0.9, "V")),
            (units_pb2.Current(amperes=2e-5), (2e-5, "A")),
            (units_pb2.Frequency(hertz=1e6), (1e6, "Hz")),
            (units_pb2.Angle(degrees=60.0), (60.0, "deg")),
            (units_pb2.Area(square_meters=24.4e-12), (24.4e-12, "m^2")),
            # A length in meters, as `length_m` converts it.
            (units.nm(37575), (37.575e-6, "m")),
        ):
            with self.subTest(type(message).__name__):
                self.assertEqual(units.quantity(message), expected)

    def test_every_unit_message_of_one_value_is_a_quantity(self) -> None:
        """Each message of units.proto that holds one value gives it, in
        the unit that reports state: all but a length, which holds whole
        nanometers or micrometers, and a ratio, which holds a fraction."""
        expected = {
            "Voltage": "V",
            "Current": "A",
            "Resistance": "ohm",
            "Capacitance": "F",
            "Inductance": "H",
            "Charge": "C",
            "Frequency": "Hz",
            "Duration": "s",
            "Temperature": "degC",
            "Energy": "J",
            "Area": "m^2",
            "Angle": "deg",
        }
        messages = units_pb2.DESCRIPTOR.message_types_by_name
        self.assertEqual(set(messages) - {"Length", "Ratio"}, set(expected))
        for name, unit in expected.items():
            with self.subTest(name):
                (field,) = messages[name].fields
                message = getattr(units_pb2, name)(**{field.name: 2.5})
                self.assertEqual(units.quantity(message), (2.5, unit))

    def test_a_ratio_isnt_a_quantity(self) -> None:
        with self.assertRaisesRegex(TypeError, "^a Ratio isn't a quantity"):
            units.quantity(units_pb2.Ratio(numerator=1, denominator=2))


if __name__ == "__main__":
    unittest.main()
