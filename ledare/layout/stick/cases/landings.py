"""The landings' schematics: columns that land on a tap row's rail where
the row's contacts are strapped to it, or on a collector's track between
its contacts (landings_*.stk), moved from the pictures' landing_cases.py by
the same names, so that the cells are named alike:

- `landing_tail` (the cases `between` and `beyond`): the preamplifier's
  tail and bias row, `M5 M0 | M0 M5` at its sizes, its sources strapped
  down to vss's rail, and vss's pins landing on the rail between those
  straps, or beyond the row's ends on the rail taken on to them;
- `landing_over` (`over`): a landing on a strap's foot, the lower row's
  source rising to a landing on the rail at its x, where the upper row's
  source is strapped down to it;
- `landing_near` (`near`): as `over`, the upper row's contacts on vss
  either side, so that each strap's foot stands within m1's spacing of
  the landing's pad without touching it;
- `landing_track` (`track`): the tail's six drains on one track, and two
  columns landing on it from the sources of a row above.

The blocks are the rows' own, not the preamplifier, as routing and its
tests don't depend on blocks."""

from __future__ import annotations

from ledare import units
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout


@generator(
    parameters=CaseParameters, ports=[inout("tail"), inout("ibias"), ground("vss")]
)
def landing_tail(p: CaseParameters, pdk: Pdk, netlist: Netlist) -> None:
    """The preamplifier's tail, M0, which mirrors the bias that its diode,
    M5, takes, at the preamplifier's sizes on gf180mcuD: twelve fingers
    and two, 2 um wide and 1 um long."""
    core = pdk.device_class("core")
    m0 = core.nmos(w=units.um(24), l=units.um(1), fingers=12)
    m5 = core.nmos(w=units.um(4), l=units.um(1), fingers=2)
    netlist.add("M0", m0, d="tail", g="ibias", s="vss", b="vss")
    netlist.add("M5", m5, d="ibias", g="ibias", s="vss", b="vss")


@generator(parameters=CaseParameters, ports=[inout("x"), inout("y"), ground("vss")])
def landing_over(p: CaseParameters, pdk: Pdk, netlist: Netlist) -> None:
    """Two diode-connected transistors of two fingers each, whose sources
    share the axis."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist.add("M0", device, d="x", g="x", s="vss", b="vss")
    netlist.add("M1", device, d="y", g="y", s="vss", b="vss")


@generator(parameters=CaseParameters, ports=[inout("x"), inout("y"), ground("vss")])
def landing_near(p: CaseParameters, pdk: Pdk, netlist: Netlist) -> None:
    """A transistor of one finger whose source and drain are both on vss,
    either side of the axis, above the lower diode of `landing_over`: as
    long as the PDK's least on gf180mcuD and twice that on sky130A, so that
    on both, each strap's foot stands within m1's spacing of the landing on
    the axis without touching it."""
    core = pdk.device_class("core")
    length = core.min_length_nm * (2 if pdk.name == "sky130A" else 1)
    upper = core.nmos(w=units.um(1), l=length)
    lower = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist.add("M0", upper, d="vss", g="x", s="vss", b="vss")
    netlist.add("M1", lower, d="y", g="y", s="vss", b="vss")


@generator(parameters=CaseParameters, ports=[inout("x"), inout("ibias"), ground("vss")])
def landing_track(p: CaseParameters, pdk: Pdk, netlist: Netlist) -> None:
    """The tail of `landing_tail`, its drains on tail as there, and above
    it a diode-connected transistor of four fingers whose sources are on
    tail: three, the outer two of which the case `track` lands on the
    tail's track."""
    core = pdk.device_class("core")
    m0 = core.nmos(w=units.um(24), l=units.um(1), fingers=12)
    m5 = core.nmos(w=units.um(4), l=units.um(1), fingers=2)
    m1 = core.nmos(w=units.um(4), l=core.min_length_nm, fingers=4)
    netlist.add("M0", m0, d="tail", g="ibias", s="vss", b="vss")
    netlist.add("M5", m5, d="ibias", g="ibias", s="vss", b="vss")
    netlist.add("M1", m1, d="x", g="x", s="tail", b="vss")
