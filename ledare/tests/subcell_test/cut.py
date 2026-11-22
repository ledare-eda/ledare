"""A block drawn from its stick diagram, cut.stk, cut into two subcells
(stick_format.md, "Subcells"), each a `def` of the diagram drawn apart, by
a chain of its own, and placed by the block's own rows of cells: `ringed`,
M1, of two fingers, in a transistor row inside a guard ring of s, whose
lower side is its tap rail; and `held`, which places X1, the block drawn from its
own diagram, `drawn_opened`, in its own row of cells. d, g and s cross
both cuts. It names its child's target, so the build fills in its
parameters from that target's. It has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.stick_block_test.drawn import drawn
from ledare.tests.subcell_test.cut_pb2 import CutParameters


@generator(parameters=CutParameters, ports=[inout("d"), inp("g"), ground("s")])
def cut(p: CutParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm, fingers=2)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")
    netlist.add("X1", drawn(p.drawn, pdk), d="d", g="g", s="s")
