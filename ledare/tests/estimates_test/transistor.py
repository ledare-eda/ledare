"""A transistor on sky130A, whose sign-off checks hold Ledare's estimates of
what SkyWater doesn't publish, for the estimates' tests of a check's
figures: one NMOS, its source, drain and body on its substrate tap, so
that its body is on a ground port's net, as the well bias asks, and its
substrate has a channel and contacts, which the tap contacts hold. Its
target declines the one and gives its own figure for the other. Its layout
is its stick diagram, transistor.stk."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inp
from ledare.tests.estimates_test.transistor_pb2 import TransistorParameters


@generator(parameters=TransistorParameters, ports=[ground("b"), inp("g")])
def transistor(p: TransistorParameters, pdk: Pdk, netlist: Netlist) -> None:
    nmos = pdk.device_class("core").nmos(w=p.w, l=p.l)
    netlist.add("M1", nmos, d="b", g="g", s="b", b="b")
