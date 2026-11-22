"""A block drawn from its stick diagram, cut_upright.stk, whose one subcell,
`railed`, M1 below a tap rail of s exported to both of its edges, one pin
from edge to edge, stands turned a quarter in a row of cells of the block's
own layout, its rail upright (stick_format.md, "Subcells"): for testing
that a parent continues a turned subcell's upright supply rail by a column
on its own metal, at the rail's width, to its own edges, as it continues a
turned child block's. It has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.subcell_test.cut_pb2 import CutTurnedParameters


@generator(
    parameters=CutTurnedParameters,
    ports=[inout("d"), inp("g"), ground("s")],
)
def cut_upright(p: CutTurnedParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")
