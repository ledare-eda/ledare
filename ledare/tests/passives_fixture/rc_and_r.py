"""An RC from a to b, a block, and the parent's own resistor from c to d,
5 um long: a parent's resistor beside a block, whose drawn mask purposes
Magic's GDS import keeps for extraction and LVS. Its layout is its stick
diagram, rc_and_r.stk."""

from __future__ import annotations

from ledare import units
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.tests.passives_fixture.passives_fixture_pb2 import RcAndRParameters
from ledare.tests.passives_fixture.rc import rc


@generator(
    parameters=RcAndRParameters,
    ports=[inout("a"), inout("b"), inout("c"), inout("d"), ground("vss")],
)
def rc_and_r(p: RcAndRParameters, pdk: Pdk, netlist: Netlist) -> None:
    netlist.add("X1", rc(p.rc, pdk), a="a", b="b", vss="vss")
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    netlist.add("R", resistor, a="c", b="d", body="vss")
