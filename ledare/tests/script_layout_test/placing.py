"""The schematic of a block that places the block drawn from its
procedural layout, `drawn`, for testing that a parent places a script's
block as the cells that the child's own actions drew, given to it as data,
and that a tool that draws the parent in its process draws the child by its
script first (ledare/layout/child_cells.py). It names the child's target as
its child, so the build fills in its parameters from that target's. It joins
the pair's gates as `in` and its drains as `out`, the two transistors in
parallel. Its layout is its stick diagram, placing.stk, which joins the
child's pins of each net on a track on m4 over the child, the net's pin."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.script_layout_test.drawn import drawn
from ledare.tests.script_layout_test.placing_pb2 import PlacingParameters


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
