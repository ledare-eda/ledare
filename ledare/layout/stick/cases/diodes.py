"""The diodes' schematics, rows of a diode among native rows
(diodes_alone.stk, diodes_both.stk, diodes_among.stk), each diode drawn
with its own tap, whose rail is its terminal in the substrate or the
n-well (decisions/routing.md, "A row of a diode is drawn as
`passives::diode` draws one, ..."):

- `diode_alone` (the case `alone`): an N+ diode from vss, the substrate,
  to g, as Ledare's passives fixture's `diode` draws one (diode.stk), its
  cathode a column's pin and its tap's rail a pin;
- `diodes_both` (`both`): an N+ diode from vss to g below a P+ diode from
  g to w, its n-well, a column joining the two terminals on g;
- `diode_among` (`among`): an NMOS whose gate a diode below its tap row
  ties to the substrate, as an antenna's repair does, the diode's tap's
  rail joined to the tap row's by a column.

The blocks are the tests' own, not a block's, as routing and its tests
don't depend on blocks."""

from __future__ import annotations

from ledare import units
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp, out


@generator(parameters=CaseParameters, ports=[inout("g"), ground("vss")])
def diode_alone(p: CaseParameters, pdk: Pdk, netlist: Netlist) -> None:
    """An N+ diode 1 um square from vss to g."""
    diode = pdk.diode_class("ndiode").diode(w=units.um(1), l=units.um(1))
    netlist.add("D1", diode, a="vss", c="g")


@generator(parameters=CaseParameters, ports=[inout("g"), inout("w"), ground("vss")])
def diodes_both(p: CaseParameters, pdk: Pdk, netlist: Netlist) -> None:
    """An N+ diode 1 um square from vss to g, and a P+ diode 1 um square
    from g to w, the n-well's net."""
    n_plus = pdk.diode_class("ndiode").diode(w=units.um(1), l=units.um(1))
    p_plus = pdk.diode_class("pdiode").diode(w=units.um(1), l=units.um(1))
    netlist.add("D1", n_plus, a="vss", c="g")
    netlist.add("D2", p_plus, a="g", c="w")


@generator(parameters=CaseParameters, ports=[inp("g"), out("out"), ground("vss")])
def diode_among(p: CaseParameters, pdk: Pdk, netlist: Netlist) -> None:
    """An NMOS of two fingers, 2 um wide, from out to vss, its gate g,
    which an N+ diode 1 um square ties to vss."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    diode = pdk.diode_class("ndiode").diode(w=units.um(1), l=units.um(1))
    netlist.add("M1", device, d="out", g="g", s="vss", b="vss")
    netlist.add("D1", diode, a="vss", c="g")
