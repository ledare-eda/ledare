"""Schematic generator for a CMOS inverter."""

from __future__ import annotations

from ic.blocks.inverter.inverter_pb2 import InverterParameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import ground, inp, out, schematic, supply


@schematic(
    parameters=InverterParameters,
    ports=[inp("a", edge="top"), out("y", edge="top"), supply("vdd"), ground("vss")],
    drawing="""
               [vdd]
                |
                s
          *---gMPb---[vdd]
          |     d
   [a]----*     *----[y]
          |     d
          *---gMNb---[vss]
                s
                |
               [vss]
""",
)
def inverter(p: InverterParameters, pdk: Pdk) -> dict[str, Part]:
    core = pdk.device_class("core")
    return {
        "MP": core.pmos(w=p.wp, l=p.l),
        "MN": core.nmos(w=p.wn, l=p.l),
    }
