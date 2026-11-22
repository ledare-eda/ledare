"""A block drawn from its stick diagram, precise.stk, whose two transistors
are a precise matched group, which asks for no unrelated conductors and the
same metal over its gates: two NMOS of one size, each with a drain of its
own, d1 and d2, and their gate and source shared, a symmetric pair about its
row's axis, `precise_match`, their sources tied to the bulk, leaving m4 and
m5 open. For testing a parent that routes over the pair on a layer that it
leaves open, and states its group by its members' paths (`over_precise`). It
has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import Symmetric, precise_match
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.stick_block_test.drawn_pb2 import DrawnParameters


@generator(
    parameters=DrawnParameters,
    ports=[inout("d1"), inout("d2"), inp("g"), ground("s")],
)
def precise(p: DrawnParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm, fingers=p.fingers)
    for name, drain in (("M1", "d1"), ("M2", "d2")):
        netlist.add(name, nmos, d=drain, g="g", s="s", b="s")
    netlist.add_intents(Symmetric(("M1", "M2")), *precise_match(("M1", "M2")))
