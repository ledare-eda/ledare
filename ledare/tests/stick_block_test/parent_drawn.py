"""A block drawn from its stick diagram, parent_drawn.stk, that places the
block drawn from its own diagram, `drawn`, in a row of cells: for testing
that the build draws a diagram that places blocks, its rows' step and its
drawing given the cells that the child's own actions drew, never drawing
the child again (ledare/layout/layout.bzl, `_stick_actions`). It names the
child's target as its child, so the build fills in its parameters from
that target's, as `placing`'s, whose parameters it shares. It has no
layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.stick_block_test.drawn import drawn
from ledare.tests.stick_block_test.placing_pb2 import PlacingParameters


@generator(
    parameters=PlacingParameters,
    ports=[inout("d"), inp("g"), ground("s")],
)
def parent_drawn(p: PlacingParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add("X1", drawn(p.drawn, pdk), d="d", g="g", s="s")
