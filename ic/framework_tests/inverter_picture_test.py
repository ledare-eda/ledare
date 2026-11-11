"""Picture editing on the inverter (ic/blocks/inverter): every edit that
the edit tools accept on its two pictures, ROUTING and WELL_TAP, keeps its
routing, on both PDKs, but for one swap in each, which adds an order.
"""

import unittest
from collections.abc import Sequence

from ic.blocks.inverter import inverter_layout, inverter_parameters
from ic.blocks.inverter.inverter import inverter
from ic.blocks.inverter.inverter_layout import ROUTING, WELL_TAP, place_inverter
from ic.blocks.inverter.inverter_pb2 import InverterParameters
from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    Symmetry,
    expand,
    parse,
)
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    assert_edits_keep_routing,
)
from ic.ledare.pdk import pdk as pdks

PDKS = inverter_parameters.PROCESSES

# How many edits the tools accept on each picture, and what they do. In
# each, swapping a's column with vdd's strap's (A and V) adds an order:
# swapped, a's column stands next to the brackets of the vdd tap rows
# whose rails it crosses, where the strap's landing stood, so the expansion
# orders it left of each such row (`row.vdd`, and in WELL_TAP `row.well`
# too). Before, it stood left of the landing, at the rail's end, which a
# landing beyond its row's bracket isn't ordered against
# (pictures.md, "Landings on a rail"). a's column runs on to the bottom
# edge, the whole column its pin (the inverter's README, "Layout"), so the
# moves that would take another column across it are refused; and in
# WELL_TAP deleting line 11, the line under the gates' jog that a's column
# now crosses, ends its upper part where its lower one starts, so that it no
# longer faces vdd's strap below the well's rail across the line, and loses
# that order (`wire.A.top-well+1` left of `wire.V.well-bottom` on m3), its
# lower part's orders with the strap kept.
EDITS = """
ROUTING
  ROUTING: 54 same
    moves and swaps: 7 same, 1 changed
    changed: swap_columns 17>23 (orders lost 0, gained 1)
WELL_TAP
  WELL_TAP: 59 same, 1 changed
    moves and swaps: 5 same, 1 changed
    changed: delete_lines 11 (orders lost 1, gained 0), swap_columns 17>23 (orders lost 0, gained 2)
"""


def _native(pdk_name: str, p: InverterParameters) -> NativeRows:
    pdk = pdks.load(pdk_name)
    return place_inverter(p, Layout(inverter(p, pdk), pdk))


def _with_well_tap(pdk_name: str) -> InverterParameters:
    """The inverter at three times its widths, as inverter_x3, with the
    well tap between its rows, as inverter_x3 has on sky130A."""
    p = inverter_parameters.parameters(pdk_name)
    p.wn.um = round(p.wn.um * 3, 2)
    p.wp.um = round(p.wp.um * 3, 2)
    p.well_tap_between_rows = True
    return p


class InverterPictureTest(unittest.TestCase):
    def test_accepted_edits_keep_the_routing(self) -> None:
        for pdk_name in PDKS:
            with self.subTest(pdk=pdk_name):
                natives = {
                    False: _native(pdk_name, inverter_parameters.parameters(pdk_name)),
                    True: _native(pdk_name, _with_well_tap(pdk_name)),
                }

                def expanded(
                    picture: Picture, symmetry: Sequence[Symmetry]
                ) -> Expansion:
                    well = any(band.name == "well" for band in picture.bands)
                    return expand(
                        picture, natives[well], name="inverter", symmetry=symmetry
                    )

                assert_edits_keep_routing(
                    self,
                    inverter_layout,
                    [
                        (Composition(("ROUTING",)), parse(ROUTING)),
                        (Composition(("WELL_TAP",)), parse(WELL_TAP)),
                    ],
                    expanded,
                    expected=EDITS,
                )


if __name__ == "__main__":
    unittest.main()
