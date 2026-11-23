"""A block drawn from its stick diagram, capped.stk, that places the block of
one MIM capacitor, `mim`, turned a quarter, and passes its pins through as
its own: for testing that LVS of a parent whose child is turned a quarter
compares the capacitor at its own width and length, as the child's own cell
draws it, width along x, where a quarter turn lays its width along y in the
parent (proposals/done/stick_hierarchy.md, "Mirrored and turned cells"). It names
the child's target, so the build fills in its parameters from that
target's. It has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.stick_block_test.capped_pb2 import CappedParameters
from ledare.tests.stick_block_test.mim import mim


@generator(parameters=CappedParameters, ports=[inout("a"), inout("b"), ground("s")])
def capped(p: CappedParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add("XC", mim(p.mim, pdk), a="a", b="b", s="s")
