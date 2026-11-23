"""paired's schematic, of a block drawn from paired_list.stk.star, paired's
script with its row of cells written as a list of its cells, `"|"` its
axis, `["X1", "|", "X2"]`: for testing that a list writes what a pattern
does, through the drawing and the checks. It has no layout code of its own."""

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
def paired_list(p: PairedParameters, pdk: Pdk, netlist: Netlist) -> None:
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
