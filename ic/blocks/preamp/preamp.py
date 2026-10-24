"""Schematic generator for a fully differential preamplifier.

An NMOS differential pair M1/M2 with diode-connected PMOS loads M3/M4, for
a comparator's inputs: the gain is set by the ratio of the pair's and the
loads' transconductances, and the loads set the outputs' common-mode level,
a source-gate voltage below the supply. The tail M0 mirrors the bias
current, which flows into `ibias` through the diode-connected M5,
`tail_ratio` times. `outn` is M1's drain and `outp` M2's, so `outp` rises
and `outn` falls when `inp` rises above `inn`.
"""

from __future__ import annotations

from ic.blocks.preamp.preamp_pb2 import PreampParameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import (
    ParasiticSymmetry,
    Symmetric,
    minimal_match,
    moderate_match,
    precise_match,
)
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import bias, ground, inp, out, schematic, supply


@schematic(
    parameters=PreampParameters,
    # The two sides are mirror images; the tail and the bias are on the axis.
    # The input pair precise, as a comparator's is; the loads moderate; the
    # tail mirror, M5 and `tail_ratio` units of it in M0, minimal, as it
    # sets only the current (see README.md, "Matching").
    intents=[
        Symmetric(("M1", "M2")),
        Symmetric(("M3", "M4")),
        ParasiticSymmetry(),
        *precise_match(("M1", "M2")),
        *moderate_match(("M3", "M4")),
        *minimal_match(("M5", "M0")),
    ],
    ports=[
        inp("inp"),
        inp("inn"),
        out("outp"),
        out("outn"),
        bias("ibias"),
        supply("vdd"),
        ground("vss"),
    ],
    drawing="""
                [vdd]                        [vdd]
                  |                            |
                  s                            s
          *-----gM3b---[vdd]          [vdd]---bM4g-----*
          |       d                            d       |
          |       |                            |       |
          *-------*-------[outn]   [outp]------*-------*
                  |                            |
                  d                            d
         [inp]--gM1b---[vss]          [vss]---bM2g---[inn]
                  s                            s
                  |                            |
                  *-------------[tail]---------*
                                  |
        [ibias]                   d
           |                *---gM0b---[vss]
           *-----*          |     s
           |     |          |     |
           d     |          |   [vss]
   [vss]--bM5g---*----------*
           s
           |
         [vss]
""",
)
def preamp(p: PreampParameters, pdk: Pdk) -> dict[str, Part]:
    core = pdk.device_class("core")
    tail = core.nmos(
        w=p.bias.w,
        l=p.bias.l,
        fingers=p.bias.fingers,
        multiplier=p.bias.multiplier * p.tail_ratio,
    )
    return {
        "M0": tail,
        "M1": core.nmos_of(p.input),
        "M2": core.nmos_of(p.input),
        "M3": core.pmos_of(p.load),
        "M4": core.pmos_of(p.load),
        "M5": core.nmos_of(p.bias),
    }
