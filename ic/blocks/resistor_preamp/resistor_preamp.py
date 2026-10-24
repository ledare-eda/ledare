"""A differential NMOS preamplifier with physical poly-resistor loads."""

from __future__ import annotations

from ic.blocks.resistor_preamp.resistor_preamp_pb2 import ResistorPreampParameters
from ic.ledare import units
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import (
    Intent,
    ParasiticSymmetry,
    Symmetric,
    minimal_match,
    moderate_match,
    precise_match,
)
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import bias, ground, inp, out, schematic, supply

_CORE = """
                [vss]                        [vss]
                  |                            |
                  body                         body
          [vdd]--aR1b---[outn]          [vdd]--aR2b---[outp]

                [outn]                       [outp]
                  |                            |
                  d                            d
         [inp]--gM1b---[vss]          [vss]---bM2g---[inn]
                  s                            s
                  |                            |
                  *-------------[tail]---------*

        [tail]
           |
           d
 [ibias]--gM0b---[vss]
           s
           |
         [vss]
"""

_DIODE = """
        [ibias]
           |
           *-----*
           |     |
           d     |
   [vss]--bM5g---*
           s
           |
         [vss]
"""
_REPLICA = """
                [ibias]                      [ibias]
                  |                            |
                  d                            d
         [inp]--gM6b---[vss]          [vss]---bM7g---[inn]
                  s                            s
                  |                            |
                  *----------[ref]-------------*

         [ref]
           |
           d
   [vss]--bM5g---[ibias]
           s
           |
         [vss]
"""


def _drawing(p: ResistorPreampParameters) -> str:
    return _CORE + (_REPLICA if p.replica_bias else _DIODE)


def _intents(p: ResistorPreampParameters) -> list[Intent]:
    intents: list[Intent] = [
        Symmetric(("M1", "M2")),
        Symmetric(("R1", "R2")),
        ParasiticSymmetry(),
        *precise_match(("M1", "M2")),
        *moderate_match(("R1", "R2")),
        *minimal_match(("M5", "M0")),
    ]
    if p.replica_bias:
        intents.extend([Symmetric(("M6", "M7")), *minimal_match(("M6", "M7"))])
    return intents


@schematic(
    parameters=ResistorPreampParameters,
    intents=_intents,
    ports=[
        inp("inp"),
        inp("inn"),
        out("outp", edge="top"),
        out("outn", edge="top"),
        bias("ibias"),
        supply("vdd"),
        ground("vss"),
    ],
    drawing=_drawing,
)
def resistor_preamp(p: ResistorPreampParameters, pdk: Pdk) -> dict[str, Part]:
    if p.load_multiplier < 1:
        raise ValueError("load_multiplier must be positive")
    core = pdk.device_class("core")
    tail = core.nmos(
        w=p.bias.w,
        l=p.bias.l,
        fingers=p.bias.fingers,
        multiplier=p.bias.multiplier * p.tail_ratio,
    )
    parts: dict[str, Part] = {
        "M0": tail,
        "M1": core.nmos_of(p.input),
        "M2": core.nmos_of(p.input),
        "R1": pdk.resistor_class("poly_high").resistor(
            l=p.load_length, multiplier=p.load_multiplier
        ),
        "R2": pdk.resistor_class("poly_high").resistor(
            l=p.load_length, multiplier=p.load_multiplier
        ),
        "M5": core.nmos_of(p.bias),
    }
    if p.replica_bias:
        if p.tail_ratio <= 0 or p.input.fingers % p.tail_ratio:
            raise ValueError(
                "replica bias requires input fingers divisible by positive tail_ratio"
            )
        width = units.length_nm(p.input.w)
        if width % p.tail_ratio:
            raise ValueError("replica input width must divide into whole nanometers")
        replica = core.nmos(
            w=units.nm(width // p.tail_ratio),
            l=p.input.l,
            fingers=p.input.fingers // p.tail_ratio,
            multiplier=p.input.multiplier,
        )
        parts.update(M6=replica, M7=replica)
    return parts
