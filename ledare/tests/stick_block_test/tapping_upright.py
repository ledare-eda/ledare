"""A block drawn from its stick diagram, tapping_upright.stk, that places the
block drawn from its own diagram, `drawn`, once, turned a quarter, in a row
of cells, its child's tap rail of s exported to both of the child's edges,
one pin from edge to edge, which the turn stands upright: for testing that
a parent continues a child's upright supply rail by a column on its own
metal, at the rail's width, to its own edges. It names the child's target
as its child, so the build fills in its parameters from that target's, as
`tapping`'s, whose parameters it shares. It has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.stick_block_test.drawn import drawn
from ledare.tests.stick_block_test.placing_pb2 import PlacingParameters


@generator(
    parameters=PlacingParameters,
    ports=[inout("d"), inp("g"), ground("s")],
)
def tapping_upright(p: PlacingParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add("X1", drawn(p.drawn, pdk), d="d", g="g", s="s")
