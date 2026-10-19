"""Schematic generator for a five-transistor OTA.

An NMOS differential pair M1/M2 with a PMOS current-mirror load M3/M4, which
turns the pair's differential current into a single-ended output. The tail
M5 mirrors the bias current, which flows into `ibias` through the
diode-connected M6, `tail_ratio` times. `out` rises when `inp` rises above
`inn`.

The load's diode is on one side, so the circuit isn't symmetric, but the
pair and the load are mirrored pairs, which the layout mirrors: the inputs
are each other's mirror image, and the tail and the supplies their own, so
their parasitics are checked to match; `x` and `out` have no mirror image,
as the load's gates map `x` to itself and its drains to `out`.

The pair and the load are matched groups too, at the levels that the
variant's parameters give them (`input_matching`, `load_matching`), as the
variants' targets ask for different levels; the tail mirror, M6 and
`tail_ratio` units of it in M5, is minimal in every variant. README.md
says why, and what each variant's layout meets.
"""

from __future__ import annotations

from ic.blocks.ota.ota_pb2 import OtaParams
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import (
    Matching,
    bias,
    ground,
    inp,
    level,
    out,
    schematic,
    supply,
)


def _matching(p: OtaParams) -> Matching:
    return {
        ("M1", "M2"): level(p.input_matching),
        ("M3", "M4"): level(p.load_matching),
        ("M6", "M5"): "minimal",
    }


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
    mirrored=[("M1", "M2"), ("M3", "M4")],
    matching=_matching,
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
