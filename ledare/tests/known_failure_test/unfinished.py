"""A block that is unfinished on one PDK, for testing what marks a block
unfinished in `ledare_block`: one transistor, a least gate, whose source
and body join its substrate tap, whose drain is a port of its own, and
whose gate's run on m1 rises to its pin. Its layout is its stick diagram,
unfinished.stk, which its fixture's own program edits
(unfinished_edit.py). Its parameters make the gate's run long enough to
break the PDK's antenna rules, add a stub of m1 narrower than the PDK's
least, which breaks DRC's width rule, put an n-well between the transistor
and its tap, which puts it beyond the PDK's tap distance, and its
requirements ask for what only the schematic meets, no coupling into the
gate, on gf180mcuD, where its target lists each (`antenna`, `drc`,
`tap_distance` and `postlayout`); on sky130A it breaks none."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import Aggressor, Sensitive
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.known_failure_test.unfinished_pb2 import UnfinishedParameters


@generator(parameters=UnfinishedParameters, ports=[ground("b"), inp("g"), inout("d")])
def unfinished(p: UnfinishedParameters, pdk: Pdk, netlist: Netlist) -> None:
    nmos = pdk.device_class("core").nmos(w=p.w, l=p.l)
    netlist.add("M1", nmos, d="d", g="g", s="b", b="b")
    # The gate's wiring, and the drain's beside it, whose coupling the
    # spec holds to a limit of its use's, 0 where the use asks for what
    # only the schematic meets (unfinished.spec, `schematic_only`).
    netlist.add_intents(Sensitive("g"), Aggressor("d"))
