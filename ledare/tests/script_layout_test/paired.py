"""The schematic of a block drawn from its procedural layout, paired.stk.star,
that places the block drawn from its own script, `drawn`, twice, as a
mirrored row of cells: for testing that a script places blocks as the
cells that their own actions drew, given to it as data, mirrored, joins
their pins and passes them through as its own, and that a tool that draws
it in its process draws the children by their script first
(ledare/layout/child_cells.py). It names the child's target as its child,
so the build fills in its parameters from that target's. Each child joins
its pair's gates as `in` and its drains as `out`, the four transistors in
parallel; the two children stand at mirrored places about the row's axis,
a pair of the schematic's, which the rows' placement holds the mirrored
row to."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import Symmetric
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.script_layout_test.drawn import drawn
from ledare.tests.script_layout_test.paired_pb2 import PairedParameters


@generator(
    parameters=PairedParameters,
    ports=[inp("in"), inout("out"), ground("vss")],
)
def paired(p: PairedParameters, pdk: Pdk, netlist: Netlist) -> None:
    for name in ("X1", "X2"):
        netlist.add(
            name,
            drawn(p.drawn, pdk),
            inp="in",
            inn="in",
            outp="out",
            outn="out",
            vss="vss",
        )
    netlist.add_intents(Symmetric(("X1", "X2")))
