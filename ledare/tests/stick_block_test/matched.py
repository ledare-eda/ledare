"""A block drawn from its stick diagram, matched.stk, whose two transistors
are a matched group: two NMOS of one size, each with a drain of its own,
d1 and d2, and their gate and source shared, a symmetric pair about its
row's axis, `minimal_match`, their sources tied to the bulk. For
testing that a parent that places it turned a quarter reads its group where
its placement puts it, its gates running across (`turned_checks`). It has no
layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import Symmetric, minimal_match
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.stick_block_test.drawn_pb2 import DrawnParameters


@generator(
    parameters=DrawnParameters,
    ports=[inout("d1"), inout("d2"), inp("g"), ground("s")],
)
def matched(p: DrawnParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm, fingers=p.fingers)
    for name, drain in (("M1", "d1"), ("M2", "d2")):
        netlist.add(name, nmos, d=drain, g="g", s="s", b="s")
    netlist.add_intents(Symmetric(("M1", "M2")), *minimal_match(("M1", "M2")))
