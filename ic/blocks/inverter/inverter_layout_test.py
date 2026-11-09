"""The inverter's well tap between its rows (`well_tap_between_rows`,
WELL_TAP), which only a parent's variant sets, on the PDK that needs it:
it draws on each PDK, and holds the PMOS nearer its taps than its one tap
row does, which at inverter_x3's widths on sky130A is beyond 6 um, so that
the rows refuse the plain picture there.

What the layout draws at the inverter's own parameters is pinned by its
layout golden, and WELL_TAP on sky130A by inverter_x3's, in the buffer's
package, whose sign-off test holds it to sky130A's 6 um."""

from __future__ import annotations

import unittest

from ic.blocks.inverter import inverter_parameters
from ic.blocks.inverter.inverter_layout import inverter_layout
from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.signoff.tap_distance import tap_distance

# inverter_x3's widths in um, NMOS and PMOS, by PDK: three times the
# inverter's on gf180mcuD and its earlier ones on sky130A, as the buffer's
# BUILD.bazel gives them.
_X3_WIDTHS = {"gf180mcuD": (3.0, 7.5), "sky130A": (2.52, 6.3)}


class WellTapTest(unittest.TestCase):
    def test_a_well_tap_between_the_rows_draws_on_each_pdk(self) -> None:
        # inverter_x3's widths (ic/blocks/buffer/BUILD.bazel), where its
        # PMOS's one tap row holds it furthest from a tap: with the well tap,
        # nearer its taps on each PDK; without it, further on gf180mcuD, and
        # on sky130A 6.575 um away, beyond its 6 um, which the rows refuse.
        for name in inverter_parameters.PROCESSES:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                p = inverter_parameters.parameters(name)
                p.wn.um, p.wp.um = _X3_WIDTHS[name]
                worst: dict[bool, float] = {}
                for well in (True, False):
                    p.well_tap_between_rows = well
                    if name == "sky130A" and not well:
                        with self.assertRaisesRegex(
                            LayoutError, r"is 6\.575 um from .* sky130A allows 6 um"
                        ):
                            inverter_layout.draw(p, pdk)
                        continue
                    drawn = inverter_layout.draw(p, pdk)
                    self.assertEqual(
                        'tap("vdd", name="well")' in drawn.describe(), well
                    )
                    (finding,) = tap_distance.findings(
                        drawn.cell, drawn.schematic.package, Tech(pdk)
                    )
                    self.assertEqual(finding.item, "MP")
                    self.assertLessEqual(finding.value, finding.limit)
                    worst[well] = finding.value
                if False in worst:
                    self.assertLess(worst[True], worst[False])


if __name__ == "__main__":
    unittest.main()
