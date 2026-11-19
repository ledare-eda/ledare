"""A block of Python's that places the block drawn from its stick diagram,
`drawn`, for testing that a parent places a diagram child as the cells
that the child's own actions drew, given to it as data, and that a tool
that draws the parent in its process draws the child by its diagram first
(ledare/layout/child_cells.py). It names the child's target as its child,
so the build fills in its parameters from that target's."""

from __future__ import annotations

from ledare.layout.layout import Layout, layout, single_cuts
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.stick_block_test.drawn import drawn
from ledare.tests.stick_block_test.placing_pb2 import PlacingParameters


@generator(
    parameters=PlacingParameters,
    ports=[inout("d"), inp("g"), ground("s")],
)
def placing(p: PlacingParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add("X1", drawn(p.drawn, pdk), d="d", g="g", s="s")


@layout(schematic=placing)
def placing_layout(p: PlacingParameters, layout: Layout) -> None:
    """The child, its ports joined to the parent's by `connect`, which
    draws one cut where it joins them, as direct drawing does unless it
    asks for more."""
    layout.state(
        single_cuts(
            ("d", "g", "s"),
            why="connect joins the ports by one cut, as the fixture draws it",
        )
    )
    layout.instance("X1")
    for net in ("d", "g", "s"):
        layout.connect(net)
