"""Schematic generator for a five-transistor OTA.

An NMOS differential pair M1/M2 with a PMOS current-mirror load M3/M4, which
turns the pair's differential current into a single-ended output. The tail
M5 mirrors the bias current, which flows into `ibias` through the
diode-connected M6, `tail_ratio` times. `out` rises when `inp` rises above
`inn`.
"""

from __future__ import annotations

from ic.blocks.ota.ota_pb2 import OtaParams
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import bias, ground, inp, out, schematic, supply


@schematic(
    params=OtaParams,
    ports=[
        inp("inp"),
        inp("inn"),
        out("out"),
        bias("ibias"),
        supply("vdd"),
        ground("vss"),
    ],
    drawing="""
                [vdd]                    [vdd]
                  |                        |
                  s                        s
          *-----gM3b---[vdd]      [vdd]---bM4g---[x]
          |       d                        d
          |       |                        |
          *-------*-------[x]              *-------[out]
                  |                        |
                  d                        d
         [inp]--gM1b---[vss]      [vss]---bM2g---[inn]
                  s                        s
                  |                        |
                  *-----------[tail]-------*
                                |
        [ibias]                 d
           |              *---gM5b---[vss]
           *-----*        |     s
           |     |        |     |
           d     |        |   [vss]
   [vss]--bM6g---*--------*
           s
           |
         [vss]
""",
)
def ota(p: OtaParams, pdk: Pdk) -> dict[str, Part]:
    core = pdk.device_class("core")
    tail = core.nmos(
        w=p.bias.w,
        l=p.bias.l,
        fingers=p.bias.fingers,
        multiplier=p.bias.multiplier * p.tail_ratio,
    )
    return {
        "M1": core.nmos_of(p.input),
        "M2": core.nmos_of(p.input),
        "M3": core.pmos_of(p.load),
        "M4": core.pmos_of(p.load),
        "M5": tail,
        "M6": core.nmos_of(p.bias),
    }
