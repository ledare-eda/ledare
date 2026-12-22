# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The dummies' schematics: rows with dummies at their ends
(`row(..., dummies = n)`), each row's ends on its bulk, so that its dummies
are tied where they are, nothing routed to them (dummies_two.stk,
dummies_one_finger.stk):

- `dummies_two`: an NMOS of two fingers, its sources at both ends of the
  row, drawn with two dummies at each end (the case `two`), and with none,
  a tap of p+ butted against each of its sources at the row's ends
  (`butted`), which LVS takes for the substrate's, as the tap row's;
- `dummies_one_finger`: two NMOS of one finger each, of the least length,
  sharing their drain, their sources at the row's ends, with a dummy at
  each end (`one_finger`): on sky130A the dummy stands 390 nm from its end
  finger, whose head reaches 90 nm past its gate, against the row's
  280 nm.

Moved from the pictures' dummy_cases.py, whose blocks they are, by the same
names, so that the cells are named alike. The blocks are the tests' own,
not a block's, as routing and its tests don't depend on blocks."""

from __future__ import annotations

from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script


@schematic_script(parameters=CaseParameters)
def dummies_two(p: CaseParameters, pdk: Pdk) -> str:
    """An NMOS of two fingers 1 um wide, from a to vss, gated by g."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inout("a"), inout("g"), ground("vss")])
    nmos("M1", "core", d = net("a"), g = net("g"), s = net("vss"), b = net("vss"), w = 2000, l = {least}, fingers = 2)
    """


@schematic_script(parameters=CaseParameters)
def dummies_one_finger(p: CaseParameters, pdk: Pdk) -> str:
    """Two NMOS of one finger 1 um wide, of the least length, from y to
    vss, gated by b and c."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inout("y"), inout("b"), inout("c"), ground("vss")])
    nmos("M2", "core", d = net("y"), g = net("b"), s = net("vss"), b = net("vss"), w = 1000, l = {least})
    nmos("M3", "core", d = net("y"), g = net("c"), s = net("vss"), b = net("vss"), w = 1000, l = {least})
    """
