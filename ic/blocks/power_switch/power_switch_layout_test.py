"""The power switch's layout draws a width that its parameters set, and
the least where they leave it unset (a sweep clears it), so it refuses
one of 0 or less, which once stood for unset; and on sky130A its rows draw
it with every diffusion within 6 um of its taps."""

from __future__ import annotations

import unittest

from ic.blocks.power_switch import power_switch_parameters
from ic.blocks.power_switch.power_switch import power_switch
from ic.blocks.power_switch.power_switch_layout import (
    place_switch,
    power_switch_layout,
    techniques,
)
from ic.blocks.power_switch.power_switch_pb2 import PowerSwitchParameters
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.signoff import tap_distance
from ic.ledare.layout.tech import Tech
from ic.ledare.parameters_pb2 import MosfetSize
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk import pdk_pb2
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

    def test_sky130A_draws_every_diffusion_within_6_um_of_its_taps(self) -> None:
        # sky130A holds its blocks to 6 um, SkyWater's tap distance where the
        # chip doesn't mark them low tap density (proposals/signoff.md,
        # decision 4), which its descriptor gives from step 5c of that
        # proposal, and the sign-off test then holds the cell to; until
        # then it gives Magic's 15 um. So this draws the layout with a copy
        # of the descriptor at 6 um, as the rows and the lowering will hold
        # it then, and measures the cell as the sign-off check will: the
        # same cell as at 15 um, so that 5c moves nothing, and every
        # diffusion within 6 um.
        pdk = pdks.load("sky130A")
        six = pdk_pb2.Pdk()
        six.CopyFrom(pdk.descriptor)
        for rule in six.signoff.tap_distance.limits.rules:
            for step in rule.steps:
                step.distance_nm = 6000
        at_six = pdks.Pdk(six)
        p = power_switch_parameters.parameters("sky130A")
        drawn = power_switch_layout.draw(p, at_six)
        self.assertEqual(
            drawn.cell.fingerprint(),
            power_switch_layout.draw(p, pdk).cell.fingerprint(),
        )
        found = tap_distance.findings(drawn.cell, drawn.schematic.package, Tech(at_six))
        self.assertTrue(found)
        for finding in found:
            with self.subTest(item=finding.item):
                self.assertEqual(finding.limit, 6)
                self.assertLessEqual(
                    finding.value,
                    6,
                    f"{finding.item}'s diffusion is {finding.value:.3f} um from "
                    f"its taps at ({finding.x_um:g}, {finding.y_um:g}) um",
                )


if __name__ == "__main__":
    unittest.main()
