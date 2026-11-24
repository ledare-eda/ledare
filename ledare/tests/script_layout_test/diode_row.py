"""A block of one N+ diode drawn from a script, diode_row.stk.star
(procedural_layouts.md, "The rows"): D0, 1 um square, from vss, the
substrate, to bias, a row of a diode of its own, its contact on bias
landed up to m3 and taken to the cell's top edge, and its tap's rail, its
anode's, its body, each the block's pin. It has no layout code of its
own; its parameters are drawn's, which it reads none of."""

from __future__ import annotations

from ledare import units
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.script_layout_test.drawn_pb2 import DrawnParameters


@generator(parameters=DrawnParameters, ports=[inout("bias"), ground("vss")])
def diode_row(p: DrawnParameters, pdk: Pdk, netlist: Netlist) -> None:
    diode = pdk.diode_class("ndiode").diode(w=units.um(1), l=units.um(1))
    netlist.add("D0", diode, a="vss", c="bias")
