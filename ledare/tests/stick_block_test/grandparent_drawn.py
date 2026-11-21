"""A block drawn from its stick diagram, grandparent_drawn.stk, that places
`parent_drawn` twice, a block drawn from a diagram that places a block
itself: for testing that the build draws a diagram two levels above a leaf,
its drawing reading the cells that it places at every depth through its
circuit's blocks (`Block.of_package`), and that its wires continue a
child's rail pins on their own layer. Its two instances share the ports,
side by side. It has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.stick_block_test.grandparent_drawn_pb2 import (
    GrandparentDrawnParameters,
)
from ledare.tests.stick_block_test.parent_drawn import parent_drawn


@generator(
    parameters=GrandparentDrawnParameters,
    ports=[inout("d"), inp("g"), ground("s")],
)
def grandparent_drawn(
    p: GrandparentDrawnParameters, pdk: Pdk, netlist: Netlist
) -> None:
    for name in ("X1", "X2"):
        netlist.add(name, parent_drawn(p.parent, pdk), d="d", g="g", s="s")
