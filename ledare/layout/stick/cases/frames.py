# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The frames' schematics (frames_*.stk), frames side by side, moved from
the pictures' frame_cases.py by the same names, so that the cells are named
alike, as generators of the cases' parameters:

- `two_stages`: a two-stage amplifier, its first stage, its second and its
  Miller compensation each a frame, as the Miller OTA's are (the cases
  `top`, `bottom`, `level` and the pinned `top` and `bottom`);
- `wide_resistor`: `two_stages`, its resistor twelve strips in parallel,
  wider than its capacitor (`wide`);
- `two_pairs`: two differential pairs side by side, each a frame mirrored
  about its own axis (`mirrored`).

The blocks are the tests' own, not a block's, as routing and its tests
don't depend on blocks."""

from __future__ import annotations

from ledare import units
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.intents import Symmetric
from ledare.schematic.schematic import (
    Block,
    Generator,
    Netlist,
    ground,
    inp,
    out,
    supply,
)


def _two_stages(pdk: pdk_lib.Pdk, capacitor: tuple[int, int], strips: int) -> Block:
    """A two-stage amplifier: a first stage, MN1 from x to vss with its
    gate on inp and its load MP1 from vdd, biased by bias; a second, MN2
    and MP2, twice as wide, from out, MN2's gate on x; and its Miller
    compensation from x to out, a resistor RZ, 4 um long, ``strips``
    strips in parallel, from x to z, and a MIM capacitor CC, ``capacitor``
    um across and up, from z to out."""
    core = pdk.device_class("core")
    least = core.min_length_nm
    netlist = Netlist()
    first = units.um(2)
    second = units.um(4)
    netlist.add(
        "MP1", core.pmos(w=first, l=least, fingers=2), d="x", g="bias", s="vdd", b="vdd"
    )
    netlist.add(
        "MN1", core.nmos(w=first, l=least, fingers=2), d="x", g="inp", s="vss", b="vss"
    )
    netlist.add(
        "MP2",
        core.pmos(w=second, l=least, fingers=2),
        d="out",
        g="bias",
        s="vdd",
        b="vdd",
    )
    netlist.add(
        "MN2", core.nmos(w=second, l=least, fingers=2), d="out", g="x", s="vss", b="vss"
    )
    across, up = capacitor
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(across), l=units.um(up))
    netlist.add("CC", cap, a="z", b="out")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(4), multiplier=strips)
    netlist.add("RZ", unit, a="x", b="z", body="vss")
    return netlist.build(
        "two_stages",
        [supply("vdd"), inp("bias"), inp("inp"), out("out"), ground("vss")],
    )


def _pairs(pdk: pdk_lib.Pdk) -> Block:
    """Two differential pairs, MN1 and MN2, and MN3 and MN4, each pair's
    halves each other's images under the circuit's symmetry (Symmetric),
    their gates on inp and inn and their drains on outn1 and outp1, and
    outn2 and outp2, their sources on vss."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    for name, d, g in (
        ("MN1", "outn1", "inp"),
        ("MN2", "outp1", "inn"),
        ("MN3", "outn2", "inp"),
        ("MN4", "outp2", "inn"),
    ):
        netlist.add(name, device, d=d, g=g, s="vss", b="vss")
    netlist.add_intents(Symmetric(("MN1", "MN2")), Symmetric(("MN3", "MN4")))
    return netlist.build(
        "two_pairs",
        [
            inp("inp"),
            inp("inn"),
            *(out(net) for net in ("outn1", "outp1", "outn2", "outp2")),
            ground("vss"),
        ],
    )


def _stages(p: CaseParameters, pdk: pdk_lib.Pdk) -> Block:
    return _two_stages(pdk, (6, 5), 1)


def _wide(p: CaseParameters, pdk: pdk_lib.Pdk) -> Block:
    return _two_stages(pdk, (5, 6), 12)


def _two_pairs(p: CaseParameters, pdk: pdk_lib.Pdk) -> Block:
    return _pairs(pdk)


# Named as their blocks are, `wide_resistor`'s `two_stages` too.
TWO_STAGES: Generator[CaseParameters] = Generator(
    "two_stages", CaseParameters, _stages, __name__
)
WIDE_RESISTOR: Generator[CaseParameters] = Generator(
    "two_stages", CaseParameters, _wide, __name__
)
TWO_PAIRS: Generator[CaseParameters] = Generator(
    "two_pairs", CaseParameters, _two_pairs, __name__
)
