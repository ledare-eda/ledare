"""A block of Python's that places the block drawn from its procedural
layout, `drawn`, for testing that a parent places a script's block as the
cells that the child's own actions drew, given to it as data, and that a
tool that draws the parent in its process draws the child by its script
first (ledare/layout/child_cells.py). It names the child's target as its
child, so the build fills in its parameters from that target's. It joins
the pair's gates as `in` and its drains as `out`, the two transistors in
parallel: the child's pins of a net and its image stand at one height,
where `connect`'s wires, each the width of the cell, can't join two nets."""

from __future__ import annotations

from ledare.layout.layout import Layout, layout, single_cuts
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.script_layout_test.drawn import drawn
from ledare.tests.script_layout_test.placing_pb2 import PlacingParameters

# The ports, which the parent joins to the child's.
NETS = ("in", "out", "vss")


@generator(
    parameters=PlacingParameters,
    ports=[inp("in"), inout("out"), ground("vss")],
)
def placing(p: PlacingParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add(
        "X1",
        drawn(p.drawn, pdk),
        inp="in",
        inn="in",
        outp="out",
        outn="out",
        vss="vss",
    )


@layout(schematic=placing)
def placing_layout(p: PlacingParameters, layout: Layout) -> None:
    """The child, its ports joined to the parent's by `connect`, which
    draws one cut where it joins them, as direct drawing does unless it
    asks for more."""
    layout.state(
        single_cuts(
            NETS, why="connect joins the ports by one cut, as the fixture draws it"
        )
    )
    layout.instance("X1")
    for net in NETS:
        layout.connect(net)
