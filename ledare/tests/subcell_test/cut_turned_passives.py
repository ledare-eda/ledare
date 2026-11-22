"""A block drawn from its stick diagram, cut_turned_passives.stk, whose
passives stand in subcells turned a quarter (stick_format.md, "Subcells"):
`upper`, mirrored and turned 90, draws C1, from out1 to the ground,
upright in its own frame, so that it stands turned a quarter and mirrored
in the block, and R1, from out1 to in1, turned 180 in its own row, its a at
the bottom, so that its turn and its subcell's compose too; and `wrap`, turned 270, places `capped`, which draws C2, from in2 to
out2, turned 90 in its own row, so that it stands upright in the block,
the two turns composed. Its capacitors' width and length are unlike, so
that Magic reads C1's swapped and C2's not: LVS's reference states them so
and the extraction gives each its own back (layout/turned.py). The two
subcells share no net, so the block passes their pins through. It has no
layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.subcell_test.cut_pb2 import CutTurnedPassivesParameters


@generator(
    parameters=CutTurnedPassivesParameters,
    ports=[inout("in1"), inout("out1"), inout("in2"), inout("out2"), ground("vss")],
)
def cut_turned_passives(
    p: CutTurnedPassivesParameters, pdk: Pdk, netlist: Netlist
) -> None:
    unit = pdk.resistor_class("poly_high").resistor(l=p.r_length)
    netlist.add("R1", unit, a="out1", b="in1", body="vss")
    cap = pdk.capacitor_class("mim").capacitor(w=p.c_width, l=p.c_length)
    netlist.add("C1", cap, a="out1", b="vss")
    netlist.add("C2", cap, a="in2", b="out2")
