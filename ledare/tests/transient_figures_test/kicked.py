"""A transistor on sky130A whose activity's bench drives its gate past the
supply, for the tests of a block's own figure for its transients: one
NMOS, its source, drain and body on its substrate tap, drawn from its stick
diagram, kicked.stk, as the estimates' tests' transistor is
(ledare/tests/estimates_test/transistor.stk), so that its gate is the one
node that the activity kicks past a rail."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inp
from ledare.tests.transient_figures_test.kicked_pb2 import KickedParameters


@generator(parameters=KickedParameters, ports=[ground("b"), inp("g")])
def kicked(p: KickedParameters, pdk: Pdk, netlist: Netlist) -> None:
    nmos = pdk.device_class("core").nmos(w=p.w, l=p.l)
    netlist.add("M1", nmos, d="b", g="g", s="b", b="b")
