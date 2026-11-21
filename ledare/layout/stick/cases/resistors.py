"""The resistors' schematics, resistor rows among native rows
(resistors_pair.stk, resistors_chain.stk, resistors_between.stk), moved
from the pictures' resistor_cases.py by the same names, so that the cells
are named alike:

- `resistor_pair` (the case `pair`): a resistor-loaded differential pair,
  its loads a mirrored resistor row above the pair's row and its tap;
- `resistor_chain` (`chain`): four unit resistors in one row, turned
  alternately so that each meets the next at the end that they share, as
  the voltage divider's are, a column landing on the first one's free
  terminal;
- `resistors_between` (`between`): a mirrored pair of resistors of two
  strips each, turned, between a row of PMOS current sources and a pair's
  row of NMOS, each with its tap.

The blocks are the tests' own, not a block's, as routing and its tests
don't depend on blocks."""

from __future__ import annotations

from ledare import units
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import Symmetric
from ledare.schematic.schematic import (
    Netlist,
    generator,
    ground,
    inout,
    inp,
    out,
    supply,
)


@generator(
    parameters=CaseParameters,
    ports=[
        supply("vdd"),
        inp("inp"),
        inp("inn"),
        out("outp"),
        out("outn"),
        inout("tail"),
        ground("vss"),
    ],
)
def resistor_pair(p: CaseParameters, pdk: Pdk, netlist: Netlist) -> None:
    """A differential pair of two fingers each, 2 um wide, its drains
    loaded by two unit resistors 5 um long from vdd, its sources the tail,
    a port."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    load = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    netlist.add("M1", device, d="outn", g="inp", s="tail", b="vss")
    netlist.add("M2", device, d="outp", g="inn", s="tail", b="vss")
    netlist.add("R1", load, a="vdd", b="outn", body="vss")
    netlist.add("R2", load, a="vdd", b="outp", body="vss")
    netlist.add_intents(Symmetric(("M1", "M2")), Symmetric(("R1", "R2")))


@generator(parameters=CaseParameters, ports=[inp("vin"), out("out"), ground("vss")])
def resistor_chain(p: CaseParameters, pdk: Pdk, netlist: Netlist) -> None:
    """Four unit resistors 2 um long in a chain from vin to vss, out
    between the second and the third, as a voltage divider's legs."""
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(2))
    nets = ["vin", "top1", "out", "bottom1", "vss"]
    for k, (a, b) in enumerate(zip(nets, nets[1:], strict=False)):
        netlist.add(f"R{k}", unit, a=a, b=b, body="vss")


@generator(
    parameters=CaseParameters,
    ports=[
        supply("vdd"),
        inp("bias"),
        inp("inp"),
        inp("inn"),
        out("x1"),
        out("x2"),
        ground("vss"),
    ],
)
def resistors_between(p: CaseParameters, pdk: Pdk, netlist: Netlist) -> None:
    """PMOS current sources of two fingers each, from vdd to x1 and x2,
    each through a resistor of two strips, 2 um long, to y1 and y2, the
    drains of an NMOS pair of two fingers each."""
    core = pdk.device_class("core")
    least = core.min_length_nm
    source = core.pmos(w=units.um(2), l=least, fingers=2)
    device = core.nmos(w=units.um(2), l=least, fingers=2)
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(2), multiplier=2)
    netlist.add("MP1", source, d="x1", g="bias", s="vdd", b="vdd")
    netlist.add("MP2", source, d="x2", g="bias", s="vdd", b="vdd")
    netlist.add("R1", unit, a="y1", b="x1", body="vss")
    netlist.add("R2", unit, a="y2", b="x2", body="vss")
    netlist.add("MN1", device, d="y1", g="inp", s="vss", b="vss")
    netlist.add("MN2", device, d="y2", g="inn", s="vss", b="vss")
    netlist.add_intents(
        Symmetric(("MP1", "MP2")), Symmetric(("R1", "R2")), Symmetric(("MN1", "MN2"))
    )
