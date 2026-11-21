"""A MIM capacitor over a resistor, in series, on rows of the tests' own,
as a Miller compensation's are: `over`, the block, and `place`, the
capacitor's row above the resistor's, whose upper terminal stands under
the capacitor. fill_exclusion_test reads them, and the routing pictures'
capacitor_cases.py routes them (its OVER).

The block is the tests' own, not a block's, as the layout and its tests
don't depend on blocks.
"""

from __future__ import annotations

from ledare import units
from ledare.layout.layout import Layout, NativeRows, capacitors, resistors
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Netlist, ground, inout


def over(pdk: pdk_lib.Pdk) -> Block:
    """A MIM capacitor 6 by 5 um from z to out, its bottom plate out's, in
    series with a unit resistor 4 um long from x to z, its body vss."""
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(6), l=units.um(5))
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(4))
    netlist = Netlist()
    netlist.add("CC", cap, a="z", b="out")
    netlist.add("RZ", unit, a="x", b="z", body="vss")
    return netlist.build("capacitor_over", [inout("out"), inout("x"), ground("vss")])


def place(layout: Layout) -> NativeRows:
    """The capacitor's row, its contacts on the left, above the
    resistor's, flipped."""
    return layout.place_rows(
        capacitors("CC", name="cc", contacts="left"),
        resistors("RZ", name="rz", flipped=("RZ",)),
    )
