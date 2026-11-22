"""The schematic of a block drawn from its procedural layout, stacked.stk.star,
that places the block drawn from its own script, `drawn`, twice, one above
the other: for testing that a script's rows of cells meet, abutting, the
upper child's pins touching the lower's on nets of the parent's, that the
drawing checks the meets, places the cells and passes their pins through, a
pin of a port that the schematic places at an edge only where it reaches
that edge, and that its routes take the cells' pins by `access` and
`collect`. It names the child's target as its child, so the build fills in
its parameters from that target's.

X1 and X2 are joined alike, in parallel: their gates on `g1` and `g2`,
which the two children meet on, their drains on `q`, and their grounds,
which meet too. The schematic places `q` at the top edge, which X1's pins
of it reach."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.script_layout_test.drawn import drawn
from ledare.tests.script_layout_test.stacked_pb2 import StackedParameters


@generator(
    parameters=StackedParameters,
    ports=[inp("g1"), inp("g2"), inout("q", edge="top"), ground("vss")],
)
def stacked(p: StackedParameters, pdk: Pdk, netlist: Netlist) -> None:
    child = drawn(p.drawn, pdk)
    for name in ("X1", "X2"):
        netlist.add(name, child, inp="g1", inn="g2", outp="q", outn="q", vss="vss")
