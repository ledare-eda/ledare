"""A block drawn from its procedural layout, over_precise_outer.stk.star,
that places the block over a precise pair, `over_precise_script`, as X3,
and states the precise pair's group, X3's X1's, by its members' paths two
levels down, "X3/X1/M1": for testing that a script names a group at any
depth through the blocks that it places. Its ports are its child's, whose
pins it passes through. It names its child's target, so the build fills in
its parameters from that target's. It has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.stick_block_test.over_precise import over_precise
from ledare.tests.stick_block_test.over_precise_outer_pb2 import (
    OverPreciseOuterParameters,
)


@generator(
    parameters=OverPreciseOuterParameters,
    ports=[
        inout("d1"),
        inout("d2"),
        inp("g"),
        ground("s"),
        inout("a"),
        inout("n"),
    ],
)
def over_precise_outer(
    p: OverPreciseOuterParameters, pdk: Pdk, netlist: Netlist
) -> None:
    netlist.add(
        "X3",
        over_precise(p.over_precise, pdk),
        d1="d1",
        d2="d2",
        g="g",
        s="s",
        a="a",
        n="n",
    )
