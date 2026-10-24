"""Schematic generator for a buffer: two inverters in a chain.

The second inverter is larger, to drive larger loads; the first one drives
it. Each is an instance of the inverter block, sized by the buffer's
parameters.
"""

from __future__ import annotations

from ic.blocks.buffer.buffer_pb2 import BufferParameters
from ic.blocks.inverter.inverter import inverter
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import ground, inp, out, schematic, supply


@schematic(
    parameters=BufferParameters,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
    drawing="""
    X1([a] y [vdd] [vss])     X2(a [y] [vdd] [vss])
           |                     |
           *--------[mid]--------*
""",
)
def buffer(p: BufferParameters, pdk: Pdk) -> dict[str, Part]:
    return {"X1": inverter(p.first, pdk), "X2": inverter(p.second, pdk)}
