"""A low-pass filter of passives that its rows turn, for testing them
through DRC, LVS and post-layout simulation: two resistors in series, R1
from in to mid and R2 from mid to out, a mirrored pair (`Mirrored`), each
laid across, R1 turned 90 and R2 270, so that their ends on mid face each
other at the axis; and a MIM capacitor from out to the ground, C1, its
width and its length unlike, turned a quarter, so that Magic reads them
swapped (layout/turned.py). Its Python layout is turned_rc_layout.py's;
`turned_rc_drawn` draws it from a stick diagram, and `turned_rc_script`
from a procedural layout."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import Mirrored
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.turned_passives_test.turned_rc_pb2 import TurnedRcParameters


@generator(
    parameters=TurnedRcParameters,
    ports=[inout("in"), inout("out"), ground("vss")],
)
def turned_rc(p: TurnedRcParameters, pdk: Pdk, netlist: Netlist) -> None:
    unit = pdk.resistor_class("poly_high").resistor(l=p.r_length)
    netlist.add("R1", unit, a="in", b="mid", body="vss")
    netlist.add("R2", unit, a="out", b="mid", body="vss")
    netlist.add_intents(Mirrored(("R1", "R2")))
    cap = pdk.capacitor_class("mim").capacitor(w=p.c_width, l=p.c_length)
    netlist.add("C1", cap, a="out", b="vss")
