"""The capacitors' schematics, capacitor rows among native rows
(capacitors_*.stk), with the pictures' capacitor_cases.py's names, so that
the cells are named alike:

- `capacitor_over` (the case `over`): `over`, which
  ledare/layout/capacitor_case.py places too, a MIM capacitor over a resistor in series, as a Miller
  compensation's are, as a generator of the cases' parameters;
- `capacitor_among` (`among`): a capacitor between the rows of a
  common-source stage, from its drains to its input's gate, moved from
  capacitor_cases.py;
- `guarded_input` (`guarded`, on gf180mcuD alone): an NMOS input below a
  capacitor 85 um square, from out to its gate, whose fill exclusion asks
  for a substrate tie between it and each channel within 20 um of it on
  GF180MCU (DCF.11b), moved from capacitor_cases.py, its capacitor's side
  fixed.

The blocks are the tests' own, not a block's, as routing and its tests
don't depend on blocks."""

from __future__ import annotations

from ledare import units
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import (
    Block,
    Generator,
    Netlist,
    generator,
    ground,
    inout,
    inp,
    out,
    supply,
)


def over(pdk: pdk_lib.Pdk) -> Block:
    """A MIM capacitor 6 by 5 um from z to out, its bottom plate out's, in
    series with a unit resistor 4 um long from x to z, its body vss."""
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(6), l=units.um(5))
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(4))
    netlist = Netlist()
    netlist.add("CC", cap, a="z", b="out")
    netlist.add("RZ", unit, a="x", b="z", body="vss")
    return netlist.build("capacitor_over", [inout("out"), inout("x"), ground("vss")])


# The guarded case's capacitor's side, which breaks SKY130's capm.12.
GUARDED_SIDE = units.um(85)


def _over(p: CaseParameters, pdk: Pdk) -> Block:
    return over(pdk)


# Named as `over` names its block.
capacitor_over: Generator[CaseParameters] = Generator(
    "capacitor_over", CaseParameters, _over, __name__
)


@generator(
    parameters=CaseParameters,
    ports=[supply("vdd"), inp("bias"), inp("inp"), out("out"), ground("vss")],
)
def capacitor_among(p: CaseParameters, pdk: Pdk, netlist: Netlist) -> None:
    """A common-source stage: an NMOS input of two fingers, 2 um wide, from
    out to vss, its PMOS current source of two fingers from vdd, biased by
    bias, and a MIM capacitor 6 by 5 um from out to the input's gate,
    inp."""
    core = pdk.device_class("core")
    least = core.min_length_nm
    source = core.pmos(w=units.um(2), l=least, fingers=2)
    device = core.nmos(w=units.um(2), l=least, fingers=2)
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(6), l=units.um(5))
    netlist.add("MP", source, d="out", g="bias", s="vdd", b="vdd")
    netlist.add("MN", device, d="out", g="inp", s="vss", b="vss")
    netlist.add("CC", cap, a="out", b="inp")


@generator(parameters=CaseParameters, ports=[inp("inp"), out("out"), ground("vss")])
def guarded_input(p: CaseParameters, pdk: Pdk, netlist: Netlist) -> None:
    """An NMOS input of two fingers, 2 um wide, from out to vss, and a MIM
    capacitor `GUARDED_SIDE` square from out to its gate, inp."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    cap = pdk.capacitor_class("mim").capacitor(w=GUARDED_SIDE, l=GUARDED_SIDE)
    netlist.add("MN", device, d="out", g="inp", s="vss", b="vss")
    netlist.add("CC", cap, a="out", b="inp")
