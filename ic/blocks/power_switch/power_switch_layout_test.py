"""The power switch's layout draws a width that its parameters set, and
the least where they leave it unset (a sweep clears it), so it refuses
one of 0 or less, which once stood for unset."""

from __future__ import annotations

import unittest

from ic.blocks.power_switch.power_switch import power_switch
from ic.blocks.power_switch.power_switch_layout import place_switch, techniques
from ic.blocks.power_switch.power_switch_pb2 import PowerSwitchParameters
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.parameters_pb2 import MosfetSize
from ic.ledare.pdk import pdk as pdks
from ic.ledare.units_pb2 import Length


def _parameters(**widths: Length) -> PowerSwitchParameters:
    header = MosfetSize(w=Length(um=250), l=Length(um=0.28), fingers=50)
    return PowerSwitchParameters(header=header, **widths)


class PowerSwitchLayoutTest(unittest.TestCase):
    def test_unset_widths_are_the_least(self) -> None:
        p = _parameters()
        self.assertEqual(techniques(p), ())
        pdk = pdks.load("gf180mcuD")
        native = place_switch(Layout(power_switch(p, pdk), pdk), p)
        self.assertEqual(dict(native.rail_widths), {})

    def test_a_width_of_zero_is_refused(self) -> None:
        with self.assertRaisesRegex(LayoutError, "wire_width is 0 nm; unset"):
            techniques(_parameters(wire_width=Length(nm=0)))
        pdk = pdks.load("gf180mcuD")
        p = _parameters(rail_width=Length(um=-1))
        with self.assertRaisesRegex(LayoutError, "rail_width is -1000 nm; unset"):
            place_switch(Layout(power_switch(p, pdk), pdk), p)


if __name__ == "__main__":
    unittest.main()
