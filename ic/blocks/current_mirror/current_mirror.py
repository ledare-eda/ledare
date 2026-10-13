"""Schematic generator for an NMOS current mirror."""

from __future__ import annotations

from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParams
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import ground, inout, schematic


@schematic(
    params=CurrentMirrorParams,
    ports=[inout("iin"), inout("iout"), ground("vss")],
    drawing="""
       [iin]          [iout]
         |              |
         *-----*        |
         |     |        |
         d     |        d
  [vss]-bM1g---*------gM2b-[vss]
         s              s
         |              |
       [vss]          [vss]
""",
)
def current_mirror(p: CurrentMirrorParams, pdk: Pdk) -> dict[str, Part]:
    core = pdk.device_class("core")
    fingers = p.fingers or 1
    return {
        "M1": core.nmos(w=p.w, l=p.l, fingers=fingers),
        "M2": core.nmos(w=p.w, l=p.l, fingers=fingers, multiplier=p.ratio or 1),
    }
