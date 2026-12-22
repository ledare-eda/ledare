# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The capacitors' schematics, capacitor rows among native rows
(capacitors_*.stk), with the pictures' capacitor_cases.py's names, so that
the cells are named alike:

- `capacitor_over` (the case `over`): a MIM capacitor over a resistor in
  series, as a Miller compensation's are, as a generator of the cases'
  parameters;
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
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import build_script, schematic_script
from ledare.schematic.schematic import Block

# The guarded case's capacitor's side, which breaks SKY130's capm.12.
GUARDED_SIDE = units.um(85)

_OVER = """
ports([inout("out"), inout("x"), ground("vss")])
capacitor("CC", "mim", a = net("z"), b = net("out"), w = 6000, l = 5000)
resistor("RZ", "poly_high", a = net("x"), b = net("z"), body = net("vss"), l = 4000)
"""

# Named as `over` names its block.
capacitor_over = schematic_script(
    "capacitor_over",
    _OVER,
    parameters=CaseParameters,
    module=__name__,
)


def over(pdk: Pdk) -> Block:
    """A MIM capacitor 6 by 5 um from z to out, its bottom plate out's, in
    series with a unit resistor 4 um long from x to z, its body vss."""
    return build_script("capacitor_over", _OVER, pdk)


@schematic_script(parameters=CaseParameters)
def capacitor_among(p: CaseParameters, pdk: Pdk) -> str:
    """A common-source stage: an NMOS input of two fingers, 2 um wide, from
    out to vss, its PMOS current source of two fingers from vdd, biased by
    bias, and a MIM capacitor 6 by 5 um from out to the input's gate,
    inp."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([supply("vdd"), inp("bias"), inp("inp"), out("out"), ground("vss")])
    pmos("MP", "core", d = net("out"), g = net("bias"), s = net("vdd"), b = net("vdd"), w = 2000, l = {least}, fingers = 2)
    nmos("MN", "core", d = net("out"), g = net("inp"), s = net("vss"), b = net("vss"), w = 2000, l = {least}, fingers = 2)
    capacitor("CC", "mim", a = net("out"), b = net("inp"), w = 6000, l = 5000)
    """


@schematic_script(parameters=CaseParameters)
def guarded_input(p: CaseParameters, pdk: Pdk) -> str:
    """An NMOS input of two fingers, 2 um wide, from out to vss, and a MIM
    capacitor `GUARDED_SIDE` square from out to its gate, inp."""
    least = pdk.device_class("core").min_length_nm
    side = units.length_nm(GUARDED_SIDE)
    return f"""
    ports([inp("inp"), out("out"), ground("vss")])
    nmos("MN", "core", d = net("out"), g = net("inp"), s = net("vss"), b = net("vss"), w = 2000, l = {least}, fingers = 2)
    capacitor("CC", "mim", a = net("out"), b = net("inp"), w = {side}, l = {side})
    """
