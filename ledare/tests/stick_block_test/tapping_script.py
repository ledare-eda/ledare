"""A block drawn from its procedural layout, tapping_script.stk.star, that
places the block drawn from its own diagram, `drawn`, twice side by side in
a row of cells, its child's tap rail of s exported to both of the child's
edges, one pin from edge to edge, a rail as a parent's rows read it, as
`tapping` does from its diagram: for testing that a script continues a
child's rail pin at its width, on its own metal, from each end of it, to its
own edges and between the two, and pins each outer piece. It names the child's target as its child, so the build fills in
its parameters from that target's. It has no layout code of its own."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.stick_block_test.drawn import drawn
from ledare.tests.stick_block_test.tapping_script_pb2 import TappingScriptParameters


@generator(
    parameters=TappingScriptParameters,
    ports=[inout("d"), inp("g"), ground("s")],
)
def tapping_script(p: TappingScriptParameters, pdk: Pdk, netlist: Netlist) -> None:
    for name in ("X1", "X2"):
        netlist.add(name, drawn(p.drawn, pdk), d="d", g="g", s="s")
