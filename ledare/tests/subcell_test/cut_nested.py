"""The block of cut.py drawn from a diagram whose subcells nest, cut_nested.stk
(stick_format.md, "Subcells", "Its depth"): cut's two subcells, `ringed` and
`held`, placed by a third, `both`, which the block's own layout places, so
that its build draws two levels of subcells, the block's `subcell_depth`.
Its circuit is cut's, M1 and X1, the block drawn from its own diagram,
`drawn_opened`, so that the two layouts draw the same devices, one cut
deeper. It has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.stick_block_test.drawn import drawn
from ledare.tests.subcell_test.cut_pb2 import CutParameters


@generator(parameters=CutParameters, ports=[inout("d"), inp("g"), ground("s")])
def cut_nested(p: CutParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm, fingers=2)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")
    netlist.add("X1", drawn(p.drawn, pdk), d="d", g="g", s="s")
