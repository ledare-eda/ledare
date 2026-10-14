"""Tests for reading parameter files."""

from __future__ import annotations

import unittest

from ic.ledare import parameters, units
from ic.ledare.parameters_pb2 import MosfetSize


class ParseTest(unittest.TestCase):
    def test_defaults(self) -> None:
        size = parameters.parse("w { um: 2 } l { um: 0.15 }", MosfetSize)
        self.assertEqual(units.length_nm(size.w), 2000)
        self.assertEqual((size.fingers, size.multiplier), (1, 1))
        self.assertFalse(size.HasField("fingers"))

    def test_explicit_zero_is_kept(self) -> None:
        size = parameters.parse("w { um: 2 } l { um: 0.15 } fingers: 0", MosfetSize)
        self.assertEqual(size.fingers, 0)

    def test_missing_required_field(self) -> None:
        with self.assertRaisesRegex(parameters.ParameterError, "x.textproto: .* l$"):
            parameters.parse("w { um: 2 }", MosfetSize, "x.textproto")

    def test_unknown_field(self) -> None:
        with self.assertRaisesRegex(parameters.ParameterError, "width"):
            parameters.parse("width { um: 2 }", MosfetSize)


if __name__ == "__main__":
    unittest.main()
