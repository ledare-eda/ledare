"""Schematic generator for an NMOS current mirror."""

from __future__ import annotations

from blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import moderate_match
from ledare.schematic.parts import Part
from ledare.schematic.schematic import ground, inout, schematic


@schematic(
    parameters=CurrentMirrorParameters,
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
    # Moderate, as a mirror that sets a ratio is (see README.md, "Matching").
    intents=[*moderate_match(("M1", "M2"))],
)
def current_mirror(p: CurrentMirrorParameters, pdk: Pdk) -> dict[str, Part]:
    core = pdk.device_class("core")
    return {
        "M1": core.nmos(w=p.w, l=p.l, fingers=p.fingers),
        "M2": core.nmos(w=p.w, l=p.l, fingers=p.fingers, multiplier=p.ratio),
    }
