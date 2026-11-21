"""The stage of Ledare's shared chain fixture: two NMOS in one row, M1's
drain driving M2's gate by the stage's own net x, each `w` wide. Its layout
is its stick diagram, stage.stk: its input's pin an m3 column from M1's
gate down to its bottom edge, its output's one from M2's drain up to its
top edge, both a via's pad wide, and its ground the tap's rail from edge to
edge, leaving m4 open for a parent's tracks over it."""

from __future__ import annotations

from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inp, out
from ledare.tests.chain_fixture.chain_fixture_pb2 import StageParameters


@generator(parameters=StageParameters, ports=[inp("a"), out("y"), ground("vss")])
def stage(p: StageParameters, pdk: Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    nmos = core.nmos(w=p.w, l=core.min_length_nm)
    netlist.add("M1", nmos, d="x", g="a", s="vss", b="vss")
    netlist.add("M2", nmos, d="y", g="x", s="vss", b="vss")
