"""Schematic generator for a bank of binary-weighted NMOS current sinks.

The reference current flows into `ibias` through the diode-connected M0,
and M1 to M4 mirror it: outa and outb sink the reference current, outc
twice and outd four times it. Every transistor is a whole number of
copies of one unit transistor, so that the ratios don't depend on the
unit's size. The layout puts a dummy finger at each end of its rows, so
that every unit has the same neighbours: the rows' own, which the
schematic doesn't have (see README.md, "Dummies and turning").
"""

from __future__ import annotations

from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import (
    Aggressor,
    ParasiticSymmetry,
    Symmetric,
    precise_match,
)
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import bias, ground, out, schematic

# The outputs, by transistor: their nets and weights.
OUTPUTS = {"M1": ("outa", 1), "M2": ("outb", 1), "M3": ("outc", 2), "M4": ("outd", 4)}

_BANK = """
       [ibias]               [outa]               [outb]               [outc]               [outd]
          |                    |                    |                    |                    |
          *-----*              |                    |                    |                    |
          d     |              d                    d                    d                    d
  [vss]--bM0g---*     [ibias]-gM1b-[vss]   [ibias]-gM2b-[vss]   [ibias]-gM3b-[vss]   [ibias]-gM4b-[vss]
          s                    s                    s                    s                    s
          |                    |                    |                    |                    |
        [vss]                [vss]                [vss]                [vss]                [vss]
"""


@schematic(
    parameters=MirrorBankParameters,
    # The two unit outputs are each other's mirror image: swapping them,
    # with their ports, maps the circuit to itself.
    # The bank, 2 : 2 : 2 : 4 : 8 units, precise, as a DAC's current
    # sources are; the unit outputs, a DAC's LSB and its dummy LSB, precise
    # between themselves too, so that what they meet stays checked where
    # the bank falls short (see README.md, "Matching").
    intents=[
        Symmetric(("M1", "M2")),
        ParasiticSymmetry(),
        *precise_match(("M0", "M1", "M2", "M3", "M4")),
        *precise_match(("M1", "M2")),
        # ibias is sensitive by its bias-port role. Outputs may switch in
        # a current-steering application; the Spec bounds wiring regressions.
        *(Aggressor(net) for net, _ in OUTPUTS.values()),
    ],
    ports=[
        bias("ibias"),
        out("outa"),
        out("outb"),
        out("outc"),
        out("outd"),
        ground("vss"),
    ],
    drawing=_BANK,
)
def mirror_bank(p: MirrorBankParameters, pdk: Pdk) -> dict[str, Part]:
    core = pdk.device_class("core")

    def units(count: int) -> Part:
        return core.nmos(
            w=p.unit.w,
            l=p.unit.l,
            fingers=p.unit.fingers,
            multiplier=p.unit.multiplier * count,
        )

    parts: dict[str, Part] = {"M0": units(p.reference_units)}
    for name, (_, weight) in OUTPUTS.items():
        parts[name] = units(weight * p.reference_units)
    return parts
