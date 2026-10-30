"""The inverter's well tap between its rows (`well_tap_between_rows`,
WELL_TAP), which only a parent's variant sets, on the PDK that needs it:
it draws on each PDK, and holds the PMOS nearer its taps than its one tap
row does.

What the layout draws at the inverter's own parameters is pinned by its
layout golden, and WELL_TAP on sky130A by inverter_x3's, in the buffer's
package, whose layout test draws it at 6 um."""

from __future__ import annotations

import unittest

from ic.blocks.inverter import inverter_parameters
from ic.blocks.inverter.inverter_layout import inverter_layout
from ic.ledare.layout.signoff import tap_distance
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib


class WellTapTest(unittest.TestCase):
    def test_a_well_tap_between_the_rows_draws_on_each_pdk(self) -> None:
        # Three times the inverter's widths, as inverter_x3's, where its
        # PMOS's one tap row holds it furthest from a tap.
        for name in inverter_parameters.PROCESSES:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                p = inverter_parameters.parameters(name)
                p.wn.um = round(p.wn.um * 3, 2)
                p.wp.um = round(p.wp.um * 3, 2)
                worst: dict[bool, float] = {}
                for well in (False, True):
                    p.well_tap_between_rows = well
                    drawn = inverter_layout.draw(p, pdk)
                    self.assertEqual(
                        'tap("vdd", name="well")' in drawn.describe(), well
                    )
                    (finding,) = tap_distance.findings(
                        drawn.cell, drawn.schematic.package, Tech(pdk)
                    )
                    self.assertEqual(finding.item, "MP")
                    worst[well] = finding.value
                self.assertLess(worst[True], worst[False])


if __name__ == "__main__":
    unittest.main()
