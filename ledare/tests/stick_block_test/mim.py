"""A block drawn from its stick diagram, mim.stk, of one MIM capacitor, its
width and its length unlike, and the substrate's tie to its ground port, s,
by the tap of a dummy NMOS, every terminal on s, as the rows draw a tap
beside transistors: for testing that a parent that places it turned
a quarter passes LVS, which compares the capacitor in the child's own cell,
as its row drew it, width along x (`capped`). It has no layout code of its
own."""

from __future__ import annotations

from ledare import units
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.stick_block_test.mim_pb2 import MimParameters


@generator(parameters=MimParameters, ports=[inout("a"), inout("b"), ground("s")])
def mim(p: MimParameters, pdk: Pdk, netlist: Netlist) -> None:
    part = pdk.capacitor_class("mim").capacitor(w=p.w, l=p.l)
    netlist.add("C1", part, a="a", b="b")
    core = pdk.device_class("core")
    dummy = core.nmos(w=units.nm(560), l=core.min_length_nm)
    netlist.add("M1", dummy, d="s", g="s", s="s", b="s")
