"""Picture expansion, editing and lowering on the power switch
(ic/blocks/power_switch), whose picture states its supplies' widths: the
widths draw the same graph but for the segments' widths, the lowering
draws arrays of cuts where the wide wires meet and keeps the contacts'
vias at two cuts, every edit that the edit tools accept keeps its
routing, and it draws the same under other names, on both PDKs.
"""

import unittest
from collections.abc import Sequence
from dataclasses import replace

from ic.blocks.power_switch import power_switch_layout, power_switch_parameters
from ic.blocks.power_switch.power_switch import power_switch
from ic.blocks.power_switch.power_switch_layout import ROUTING, place_switch
from ic.blocks.power_switch.power_switch_pb2 import PowerSwitchParameters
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
from ic.ledare.layout.routing.renaming import drawn, fingerprints
from ic.ledare.pdk import pdk as pdks

PDKS = power_switch_parameters.PROCESSES

# How many edits the tools accept on the picture, and what they do.
EDITS = """
ROUTING
  ROUTING: 75 same
    moves and swaps: 20 same
"""


def _layout(pdk_name: str, p: PowerSwitchParameters) -> tuple[Layout, NativeRows]:
    pdk = pdks.load(pdk_name)
    layout = Layout(power_switch(p, pdk), pdk)
    return layout, place_switch(layout, p)


def _least(p: PowerSwitchParameters) -> PowerSwitchParameters:
    least = PowerSwitchParameters()
    least.CopyFrom(p)
    least.ClearField("wire_width")
    least.ClearField("rail_width")
    return least


class PowerSwitchPictureTest(unittest.TestCase):
    def test_widths_size_the_same_graph(self) -> None:
        # The statement is a width of the supplies in the graph, which the
        # lowering draws, and changes nothing else of it.
        for pdk_name in PDKS:
            with self.subTest(pdk=pdk_name):
                p = power_switch_parameters.parameters(pdk_name)
                layout, native = _layout(pdk_name, p)
                stated = power_switch_layout.expansion(p, native).graph
                least = power_switch_layout.expansion(_least(p), native).graph
                self.assertEqual(
                    [(w.nets, w.nm) for w in stated.widths], [(("vdd", "vvdd"), 1500)]
                )
                self.assertEqual(least.widths, ())
                self.assertEqual(replace(stated, widths=()), least)

    def test_arrays_where_the_wide_wires_meet(self) -> None:
        for pdk_name in PDKS:
            with self.subTest(pdk=pdk_name):
                p = power_switch_parameters.parameters(pdk_name)
                pdk = pdks.load(pdk_name)
                cells = [
                    power_switch_layout.power_switch_layout.draw(parameters, pdk).cell
                    for parameters in (p, _least(p))
                ]
                stated, least = (
                    {
                        (layer, net): len(
                            [
                                s
                                for s in cell.shapes
                                if s.layer == layer and s.net == net
                            ]
                        )
                        for layer in ("via1", "via2")
                        for net in ("vdd", "vvdd")
                    }
                    for cell in cells
                )
                # Two cuts where a column meets a track or a rail at least
                # width, vdd's V on the rail between the rows and W on it
                # and the two tap rows beyond them, and at each of vvdd's
                # contacts; arrays with the widths, on m2 and m3, but at
                # the contacts, whose vias stay two cuts, and at W's
                # landings, as W, on m4, keeps its least: V's landing's
                # pads on m2 are sized though vdd has no run there. On
                # sky130A, at least width, the vias at the ends of the
                # drains' tracks have no room for a second cut, which the
                # layout states (power_switch_layout.py's `cut_statements`),
                # so that the rest of each track's vias, which the lowering
                # chooses alike, take two: 58 of vvdd's 60 contacts' vias.
                contacts = {"gf180mcuD": 26, "sky130A": 60}[pdk_name]
                self.assertEqual(least[("via2", "vvdd")], 2 * 2)
                self.assertEqual(least[("via2", "vdd")], 4 * 2)
                self.assertGreaterEqual(stated[("via2", "vvdd")], 2 * 9)
                self.assertGreaterEqual(stated[("via2", "vdd")], 9 + 3 * 2)
                self.assertGreater(stated[("via1", "vdd")], least[("via1", "vdd")])
                self.assertEqual(stated[("via1", "vvdd")], contacts * 2)
                self.assertEqual(
                    least[("via1", "vvdd")],
                    {"gf180mcuD": 26 * 2, "sky130A": 58 * 2 + 2}[pdk_name],
                )

    def test_accepted_edits_keep_the_routing(self) -> None:
        for pdk_name in PDKS:
            with self.subTest(pdk=pdk_name):
                p = power_switch_parameters.parameters(pdk_name)
                _, native = _layout(pdk_name, p)

                def expanded(
                    picture: Picture, symmetry: Sequence[Symmetry]
                ) -> Expansion:
                    return expand(
                        picture,
                        native,
                        name="power_switch",
                        symmetry=symmetry,
                        techniques=power_switch_layout.techniques(p),
                    )

                assert_edits_keep_routing(
                    self,
                    power_switch_layout,
                    [(Composition(("ROUTING",)), parse(ROUTING))],
                    expanded,
                    expected=EDITS,
                )

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graph the same whatever its objects are
        # called (ic/ledare/layout/routing/renaming.py), widths included.
        for pdk_name in PDKS:
            with self.subTest(pdk=pdk_name):
                p = power_switch_parameters.parameters(pdk_name)

                def placed(p: PowerSwitchParameters = p) -> tuple[Layout, NativeRows]:
                    return _layout(pdk_name, p)

                layout, native = placed()
                expansion = power_switch_layout.expansion(p, native)
                first, renamed = fingerprints(placed, drawn(layout, expansion, native))
                self.assertEqual(renamed, first)


if __name__ == "__main__":
    unittest.main()
