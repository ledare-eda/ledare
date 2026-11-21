"""A block drawn from its stick diagram, quartered.stk, that places blocks
turned a quarter: the block drawn from its own diagram, `drawn_opened`, four
times, each alone in a row of cells, turned 90, turned 270, mirrored and
turned 90, and mirrored and turned 270. For testing that the build draws a
diagram whose children are turned a quarter, through its checks, DRC, LVS
and the sign-off among them. It names its children's targets, so the build
fills in their parameters from those targets'. It has no layout code of its
own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.stick_block_test.drawn import drawn
from ledare.tests.stick_block_test.quartered_pb2 import QuarteredParameters


@generator(
    parameters=QuarteredParameters,
    ports=[inout("d"), inp("g"), ground("s")],
)
def quartered(p: QuarteredParameters, pdk: Pdk, netlist: Netlist) -> None:
    for name in ("X1", "X2", "X3", "X4"):
        netlist.add(name, drawn(p.drawn, pdk), d="d", g="g", s="s")
