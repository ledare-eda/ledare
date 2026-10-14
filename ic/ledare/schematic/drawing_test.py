"""Tests for the Python interface to the drawing parser."""

from __future__ import annotations

import unittest

from ic.ledare.schematic import drawing

_INVERTER = """
               [vdd]
                |
                s
          *---gMPb---[vdd]
          |     d
   [a]----*     *----[y]
          |     d
          *---gMNb---[vss]
                s
                |
               [vss]
"""

_MOSFET = ("d", "g", "s", "b")


class ParseTest(unittest.TestCase):
    def test_inverter(self) -> None:
        connectivity = drawing.parse(_INVERTER, {"MP": _MOSFET, "MN": _MOSFET})
        self.assertEqual(list(connectivity.labeled_nets), ["a", "vdd", "vss", "y"])
        nets = {
            element.name: [(pin.pin, pin.net) for pin in element.pins]
            for element in connectivity.elements
        }
        self.assertEqual(
            nets["MP"], [("d", "y"), ("g", "a"), ("s", "vdd"), ("b", "vdd")]
        )
        self.assertEqual(
            nets["MN"], [("d", "y"), ("g", "a"), ("s", "vss"), ("b", "vss")]
        )

    def test_net_label_in_pin_list(self) -> None:
        connectivity = drawing.parse("X1(a [vdd])\n   |\n  [in]", {"X1": ("a", "vdd")})
        self.assertEqual(list(connectivity.labeled_nets), ["in", "vdd"])
        (element,) = connectivity.elements
        self.assertEqual(
            [(pin.pin, pin.net) for pin in element.pins], [("a", "in"), ("vdd", "vdd")]
        )

    def test_error_shows_position(self) -> None:
        with self.assertRaises(drawing.DrawingError) as raised:
            drawing.parse("\nR1 ~ R2\n", {})
        self.assertEqual((raised.exception.line, raised.exception.column), (2, 4))
        self.assertIn("R1 ~ R2\n       ^", str(raised.exception))

    def test_unknown_pin_is_an_error(self) -> None:
        with self.assertRaises(drawing.DrawingError) as raised:
            drawing.parse("[a]---qMP", {"MP": _MOSFET})
        self.assertIn("element MP has no pin 'q'", str(raised.exception))


if __name__ == "__main__":
    unittest.main()
