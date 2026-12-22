# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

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

from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script


@schematic_script(parameters=CaseParameters)
def resistor_pair(p: CaseParameters, pdk: Pdk) -> str:
    """A differential pair of two fingers each, 2 um wide, its drains
    loaded by two unit resistors 5 um long from vdd, its sources the tail,
    a port."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([
        supply("vdd"),
        inp("inp"),
        inp("inn"),
        out("outp"),
        out("outn"),
        inout("tail"),
        ground("vss"),
    ])
    nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("tail"), b = net("vss"), w = 2000, l = {least}, fingers = 2)
    nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("tail"), b = net("vss"), w = 2000, l = {least}, fingers = 2)
    resistor("R1", "poly_high", a = net("vdd"), b = net("outn"), body = net("vss"), l = 5000)
    resistor("R2", "poly_high", a = net("vdd"), b = net("outp"), body = net("vss"), l = 5000)
    intents([symmetric(part("M1"), part("M2")), symmetric(part("R1"), part("R2"))])
    """


resistor_chain = schematic_script(
    "resistor_chain",
    """
    ports([inp("vin"), out("out"), ground("vss")])
    nets = ["vin", "top1", "out", "bottom1", "vss"]
    for k in range(len(nets) - 1):
        resistor("R%d" % k, "poly_high", a = net(nets[k]), b = net(nets[k + 1]), body = net("vss"), l = 2000)
    """,
    parameters=CaseParameters,
    module=__name__,
)


@schematic_script(parameters=CaseParameters)
def resistors_between(p: CaseParameters, pdk: Pdk) -> str:
    """PMOS current sources of two fingers each, from vdd to xa and xb,
    each through a resistor of two strips, 2 um long, to y1 and y2, the
    drains of an NMOS pair of two fingers each."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([
        supply("vdd"),
        inp("bias"),
        inp("inp"),
        inp("inn"),
        out("xa"),
        out("xb"),
        ground("vss"),
    ])
    pmos("MP1", "core", d = net("xa"), g = net("bias"), s = net("vdd"), b = net("vdd"), w = 2000, l = {least}, fingers = 2)
    pmos("MP2", "core", d = net("xb"), g = net("bias"), s = net("vdd"), b = net("vdd"), w = 2000, l = {least}, fingers = 2)
    resistor("R1", "poly_high", a = net("y1"), b = net("xa"), body = net("vss"), l = 2000, multiplier = 2)
    resistor("R2", "poly_high", a = net("y2"), b = net("xb"), body = net("vss"), l = 2000, multiplier = 2)
    nmos("MN1", "core", d = net("y1"), g = net("inp"), s = net("vss"), b = net("vss"), w = 2000, l = {least}, fingers = 2)
    nmos("MN2", "core", d = net("y2"), g = net("inn"), s = net("vss"), b = net("vss"), w = 2000, l = {least}, fingers = 2)
    intents([symmetric(part("MP1"), part("MP2")), symmetric(part("R1"), part("R2")), symmetric(part("MN1"), part("MN2"))])
    """
