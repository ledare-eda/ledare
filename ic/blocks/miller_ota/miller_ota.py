"""Schematic generator for a two-stage Miller-compensated OTA.

The first stage is a PMOS differential pair M1/M2 with an NMOS
current-mirror load M3/M4, whose diode M3 is on M1's side (`x`), so that
the first stage's output `y`, M2's and M4's drains, is single-ended. The
tail M5 is `tail_ratio` copies of the diode-connected M8, which the bias
current flows out of into a sink at `ibias`. The second stage is the NMOS
common-source M6, its gate on `y`, with the PMOS current source M7,
`source_ratio` copies of M8. The Miller capacitor CC, in series with the
nulling resistor RZ, feeds the output back to `y`: CC's bottom plate is on
`out`, where its capacitance to the substrate adds to the load, and its
top plate on `n`, between it and RZ.

The second stage inverts, so `inp` is on M2, on the output's side: `out`
rises when `inp` rises above `inn`.

The mirror's diode is on one side, so the circuit isn't symmetric, but the
input pair and the mirror are mirrored pairs, which the layout mirrors:
`inp` and `inn` are each other's mirror images, and the tail and the
supplies their own; `x` and `y` have none, as the mirror's gates map `x`
to itself and its drains to `y`. The second stage, the compensation and
the bias have no mirror image in the circuit.

The input pair and the mirror are matched groups too, and the bias
mirror, M8 with its copies M5 and M7, a ratioed one, M7 held to its
units, direction and distance but not to M8's well (see README.md,
"Matching").
"""

from __future__ import annotations

from ic.blocks.miller_ota.miller_ota_pb2 import MillerOtaParameters
from ic.ledare.parameters_pb2 import MosfetSize
from ic.ledare.pdk.pdk import DeviceClass, Pdk
from ic.ledare.schematic.intents import (
    GateDirection,
    Mirrored,
    ParasiticSymmetry,
    Proximity,
    UnitDevices,
    minimal_match,
    precise_match,
)
from ic.ledare.schematic.parts import Mosfet, Part
from ic.ledare.schematic.schematic import bias, ground, inp, out, schematic, supply


def _copies(core: DeviceClass, size: MosfetSize, ratio: int) -> Mosfet:
    """`ratio` copies of a PMOS transistor of `size`, its fingers alike."""
    return core.pmos(
        w=size.w, l=size.l, fingers=size.fingers, multiplier=size.multiplier * ratio
    )


@schematic(
    parameters=MillerOtaParameters,
    # The switched-capacitor network that drives the inputs, with the
    # feedback capacitor, and the bias sink are above the amplifier, and
    # the capacitor array that the output drives below it, so a parent
    # joins the output both above, to the feedback capacitor, and below
    # (see README.md, "Spec").
    ports=[
        inp("inp", edge="top"),
        inp("inn", edge="top"),
        out("out"),
        bias("ibias", edge="top"),
        supply("vdd"),
        ground("vss"),
    ],
    drawing="""
         [vdd]                     [vdd]                     [vdd]
           |                         |                         |
           s                         s                         s
 [ibias]--gM8b---[vdd]     [ibias]--gM5b---[vdd]     [ibias]--gM7b---[vdd]
           d                         d                         d
           |                         |                         |
        [ibias]                   [tail]                     [out]


                [tail]                      [tail]
                  |                           |
                  s                           s
        [inn]---gM1b---[vdd]       [vdd]---bM2g---[inp]
                  d                           d
                  |                           |
                  *------[x]                  *------[y]
                  |                           |
                  d                           d
         [x]----gM3b---[vss]       [vss]---bM4g---[x]
                  s                           s
                  |                           |
                [vss]                       [vss]


                [out]                      [vss]
                  |                          |
                  d                          body
         [y]----gM6b---[vss]       [y]------aRZb------[n]------aCCb------[out]
                  s
                  |
                [vss]
""",
    # The input pair and the mirror precise, as the offset is theirs and
    # its random part alone leaves little of the limit to spare, as in the
    # folded-cascode OTA, which serves the same stage; the bias mirror
    # minimal, as its ratios set currents that both sides share: M8 and
    # the tail M5 at minimal, and M7 with them drawn of their units, one
    # way and near them, but not held to their n-well, as M7's ratio
    # against M5's moves the offset without mismatch only through the
    # first stage's gain, and on gf180mcuD M7 stands in the second stage's own
    # well, which `stage_gap` keeps from the input pair (decided by the
    # user, 2026-11-05; README.md, "Matching").
    intents=[
        Mirrored(("M1", "M2")),
        Mirrored(("M3", "M4")),
        ParasiticSymmetry(),
        *precise_match(("M1", "M2")),
        *precise_match(("M3", "M4")),
        *minimal_match(("M8", "M5")),
        UnitDevices(("M8", "M5", "M7")),
        GateDirection(("M8", "M5", "M7")),
        Proximity(("M8", "M5", "M7")),
    ],
)
def miller_ota(p: MillerOtaParameters, pdk: Pdk) -> dict[str, Part]:
    core = pdk.device_class("core")
    rz = pdk.resistor_class("poly_high")
    return {
        "M1": core.pmos_of(p.input),
        "M2": core.pmos_of(p.input),
        "M3": core.nmos_of(p.load),
        "M4": core.nmos_of(p.load),
        "M5": _copies(core, p.bias, p.tail_ratio),
        "M6": core.nmos_of(p.driver),
        "M7": _copies(core, p.bias, p.source_ratio),
        "M8": core.pmos_of(p.bias),
        "RZ": rz.resistor(
            l=p.rz_length,
            w=p.rz_width if p.HasField("rz_width") else None,
            multiplier=p.rz_multiplier,
        ),
        "CC": pdk.capacitor_class("mim").capacitor(w=p.cc_width, l=p.cc_length),
    }
