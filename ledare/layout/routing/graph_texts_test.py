"""Tests graph_texts.py's `drawn`: a graph kept as text, lowered on the
rows that a layout placed, draws what `apply_lowering` draws of it on
those rows, their pins and their objects; a layout that placed no rows
is refused. On inverter_case.py's inverter, whose graph is kept as text."""

from __future__ import annotations

import unittest

from ledare.layout import inverter_case
from ledare.layout.errors import LayoutError
from ledare.layout.layout import Layout
from ledare.layout.routing import graph_texts
from ledare.layout.routing.lowered import apply_lowering, objects_of
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Netlist, ground, inp, out, supply

_PDKS = ("gf180mcuD", "sky130A")


def _layout(pdk: pdk_lib.Pdk) -> Layout:
    """inverter_case's inverter, its NMOS 1 um wide and its PMOS 2 um."""
    core = pdk.device_class("core")
    netlist = Netlist()
    length = core.min_length_nm
    netlist.add("MP", core.pmos(w=2000, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=1000, l=length), d="y", g="a", s="vss", b="vss")
    ports = [inp("a"), out("y"), supply("vdd"), ground("vss")]
    return Layout(netlist.build("inverter", ports), pdk)


class DrawnTest(unittest.TestCase):
    def test_it_draws_what_the_lowering_draws_on_the_layouts_rows(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                kept = _layout(pdk)
                inverter_case.place_inverter(kept)
                drawn = graph_texts.drawn(kept, inverter_case.ROUTING)
                lowered = _layout(pdk)
                native = inverter_case.place_inverter(lowered)
                graph = graph_texts.read(inverter_case.ROUTING)
                expected = apply_lowering(
                    lowered, graph, native.pins, objects_of(native)
                )
                self.assertEqual(
                    (drawn.points, drawn.shapes), (expected.points, expected.shapes)
                )
                self.assertTrue(drawn.shapes)
                self.assertEqual(
                    kept.finish().fingerprint(), lowered.finish().fingerprint()
                )

    def test_a_layout_without_rows_is_refused(self) -> None:
        layout = _layout(pdk_lib.load("gf180mcuD"))
        with self.assertRaisesRegex(
            LayoutError, "inverter.txtpb: the layout placed no rows to lower it on"
        ):
            graph_texts.drawn(layout, inverter_case.ROUTING)


if __name__ == "__main__":
    unittest.main()
