"""A block drawn from its stick diagram, cut_turned.stk, cut into three
subcells, two of them turned a quarter (stick_format.md, "Subcells"):
`ringed`, M1, of two fingers, in a guard ring of s whose lower side is its
tap rail, turned 90; `first`, M2, of one finger, above a tap rail of s,
turned 270; and `second`, M3, M2's like, upright. M2's and M3's sources are
on n, off their body, so that the source taps' check measures each against
its subcell's tap where its placement puts it. M2 and M3 are a matched
group, `minimal_match`, standing in two subcells, one of them turned a
quarter, so that M2's gate runs across where M3's runs up: the matching test
reads each where its placement puts it, and the group falls short of gate
direction, as it should. It has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import minimal_match
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.subcell_test.cut_pb2 import CutTurnedParameters


@generator(
    parameters=CutTurnedParameters,
    ports=[inout("d"), inout("d1"), inout("d2"), inout("n"), inp("g"), ground("s")],
)
def cut_turned(p: CutTurnedParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm, fingers=2)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")
    unit = core.nmos(w=p.w, l=core.min_length_nm)
    for name, drain in (("M2", "d1"), ("M3", "d2")):
        netlist.add(name, unit, d=drain, g="g", s="n", b="s")
    netlist.add_intents(*minimal_match(("M2", "M3")))
