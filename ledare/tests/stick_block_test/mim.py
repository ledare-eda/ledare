"""A block drawn from its stick diagram, mim.stk, of one MIM capacitor, its
width and its length unlike, and the substrate's tie to its ground port, s,
a rail among its passive rows alone (decisions/rows.md, "Taps are rows."):
for testing that a parent that places it turned a quarter passes LVS,
which compares the capacitor in the child's own cell, as its row drew it,
width along x (`capped`), and that a diagram ties its substrate beside a
passive row with no transistor. s joins no device of the schematic, as the
substrate is none (`no_connect`). It has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.stick_block_test.mim_pb2 import MimParameters


@generator(
    parameters=MimParameters,
    ports=[inout("a"), inout("b"), ground("s", no_connect=True)],
)
def mim(p: MimParameters, pdk: Pdk, netlist: Netlist) -> None:
    part = pdk.capacitor_class("mim").capacitor(w=p.w, l=p.l)
    netlist.add("C1", part, a="a", b="b")
