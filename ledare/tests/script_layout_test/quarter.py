"""A block of one transistor drawn from a script whose subcell is turned a
quarter, quarter.stk.star (procedural_layouts.md, "Subcells"): M1 over its
tap, drawn apart as the subcell `one`, which the block's own layout places
alone in a row of cells, turned 90, passing its pins through as the
block's. It draws no pair, so its subcell may turn a quarter. Its size is
drawn's transistors'. It has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.script_layout_test.drawn_pb2 import DrawnParameters


@generator(
    parameters=DrawnParameters,
    ports=[inp("g"), inout("d"), ground("vss")],
)
def quarter(p: DrawnParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm, fingers=p.fingers)
    netlist.add("M1", nmos, d="d", g="g", s="vss", b="vss")
