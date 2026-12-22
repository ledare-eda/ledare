# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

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
  source is strapped down to it; and (`strap_over`) its two diodes in two
  frames side by side, their rails joined end to end by a strap on m3, the
  right one taken on beyond its left end to a column on m2, below the
  strap, which it doesn't list (Sol's review of #301: a diagram that the
  front end mustn't refuse, as the column's landing stands clear of the
  strap's layer);
- `landing_run_on` (`run_on`): `fd_ota`'s left-to-right draft, three frames
  of diodes whose rails two straps on m2 join end to end, the middle one's
  taken on beyond each end to columns on m2 that neither strap lists, which
  the front end refused before the lowering could join them on the straps
  (proposals/done/lowering_construction_choices.md, step 5, family 4);
- `landing_near` (`near`): as `over`, the upper row's contacts on vss
  either side, so that each strap's foot stands within m1's spacing of
  the landing's pad without touching it;
- `landing_track` (`track`): the tail's six drains on one track, and two
  columns landing on it from the sources of a row above;
- `landing_diodes` (`diode_tracks` and `diode_strap`): two diode-connected
  transistors of the narrowest finger that holds a contact, side by side,
  so that each drain's via stands beside the gate strap of its net on m1:
  the net's contacts and gate straps joined by a wire each, on tracks
  either side of the row, and by a strap (a downstream block's bias diode,
  which the lowering refused in either form).

The blocks are the rows' own, not the preamplifier, as routing and its
tests don't depend on blocks."""

from __future__ import annotations

from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script

landing_tail = schematic_script(
    "landing_tail",
    """
    ports([inout("tail"), inout("ibias"), ground("vss")])
    nmos("M0", "core", d = net("tail"), g = net("ibias"), s = net("vss"), b = net("vss"), w = 24000, l = 1000, fingers = 12)
    nmos("M5", "core", d = net("ibias"), g = net("ibias"), s = net("vss"), b = net("vss"), w = 4000, l = 1000, fingers = 2)
    """,
    parameters=CaseParameters,
    module=__name__,
)


@schematic_script(parameters=CaseParameters)
def landing_over(p: CaseParameters, pdk: Pdk) -> str:
    """Two diode-connected transistors of two fingers each, whose sources
    share the axis."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inout("x"), inout("y"), ground("vss")])
    nmos("M0", "core", d = net("x"), g = net("x"), s = net("vss"), b = net("vss"), w = 2000, l = {least}, fingers = 2)
    nmos("M1", "core", d = net("y"), g = net("y"), s = net("vss"), b = net("vss"), w = 2000, l = {least}, fingers = 2)
    """


@schematic_script(parameters=CaseParameters)
def landing_run_on(p: CaseParameters, pdk: Pdk) -> str:
    """Four diode-connected transistors of two fingers each, the middle two
    on one net, all their sources on vss."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inout("a"), inout("b"), inout("c"), ground("vss")])
    nmos("M0", "core", d = net("a"), g = net("a"), s = net("vss"), b = net("vss"), w = 2000, l = {least}, fingers = 2)
    nmos("M1", "core", d = net("b"), g = net("b"), s = net("vss"), b = net("vss"), w = 2000, l = {least}, fingers = 2)
    nmos("M2", "core", d = net("b"), g = net("b"), s = net("vss"), b = net("vss"), w = 2000, l = {least}, fingers = 2)
    nmos("M3", "core", d = net("c"), g = net("c"), s = net("vss"), b = net("vss"), w = 2000, l = {least}, fingers = 2)
    """


@schematic_script(parameters=CaseParameters)
def landing_near(p: CaseParameters, pdk: Pdk) -> str:
    """A transistor of one finger whose source and drain are both on vss,
    either side of the axis, above the lower diode of `landing_over`: as
    long as the PDK's least on gf180mcuD and twice that on sky130A, so that
    on both, each strap's foot stands within m1's spacing of the landing on
    the axis without touching it."""
    least = pdk.device_class("core").min_length_nm
    length = least * (2 if pdk.name == "sky130A" else 1)
    return f"""
    ports([inout("x"), inout("y"), ground("vss")])
    nmos("M0", "core", d = net("vss"), g = net("x"), s = net("vss"), b = net("vss"), w = 1000, l = {length})
    nmos("M1", "core", d = net("y"), g = net("y"), s = net("vss"), b = net("vss"), w = 2000, l = {least}, fingers = 2)
    """


@schematic_script(parameters=CaseParameters)
def landing_diodes(p: CaseParameters, pdk: Pdk) -> str:
    """Two diode-connected transistors of one finger each, on one net, as
    narrow as a finger that holds a contact may be."""
    width = {"gf180mcuD": 360, "sky130A": 420}[pdk.name]
    return f"""
    ports([inout("nb"), ground("vss")])
    nmos("M0", "core", d = net("nb"), g = net("nb"), s = net("vss"), b = net("vss"), w = {width}, l = 900)
    nmos("M1", "core", d = net("nb"), g = net("nb"), s = net("vss"), b = net("vss"), w = {width}, l = 900)
    """


@schematic_script(parameters=CaseParameters)
def landing_track(p: CaseParameters, pdk: Pdk) -> str:
    """The tail of `landing_tail`, its drains on tail as there, and above
    it a diode-connected transistor of four fingers whose sources are on
    tail: three, the outer two of which the case `track` lands on the
    tail's track."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inout("x"), inout("ibias"), ground("vss")])
    nmos("M0", "core", d = net("tail"), g = net("ibias"), s = net("vss"), b = net("vss"), w = 24000, l = 1000, fingers = 12)
    nmos("M5", "core", d = net("ibias"), g = net("ibias"), s = net("vss"), b = net("vss"), w = 4000, l = 1000, fingers = 2)
    nmos("M1", "core", d = net("x"), g = net("x"), s = net("tail"), b = net("vss"), w = 4000, l = {least}, fingers = 4)
    """
