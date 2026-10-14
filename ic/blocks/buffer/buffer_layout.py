"""Layout generator for the buffer."""

from __future__ import annotations

import numpy as np

from ic.blocks.buffer.buffer import buffer
from ic.blocks.buffer.buffer_pb2 import BufferParams
from ic.blocks.inverter.inverter_layout import inverter_layout
from ic.ledare.layout.layout import Layout, Port, c_route, layout, straight_route

# The width of the supply wires, in um.
_SUPPLY_WIDTH = 1.0


def _y(port: Port) -> float:
    return float(np.asarray(port.center, dtype=float)[1])


@layout(schematic=buffer)
def buffer_layout(p: BufferParams, layout: Layout) -> None:
    """The inverters' layouts side by side, the second to the right of the
    first with its input level with the first's output, which a straight
    wire joins to it. Wires above and below the inverters join their supply
    pins, which are the edges of their bulk tie rings; the wires are
    narrower than the rings, which would otherwise make them as wide as the
    rings are long, reaching into the inverters."""
    g = layout.glayout
    first = layout.instance("X1", inverter_layout)
    second = layout.instance("X2", inverter_layout)
    gap = 4.0
    second.move(
        (
            g.snap_to_2xgrid(first.xmax - second.xmin + gap),
            g.snap_to_2xgrid(_y(first.ports["y"]) - _y(second.ports["a"])),
        )
    )
    layout.top << straight_route(g, first.ports["y"], second.ports["a"])
    for supply in ("vdd", "vss"):
        layout.top << c_route(
            g,
            first.ports[supply],
            second.ports[supply],
            width1=_SUPPLY_WIDTH,
            width2=_SUPPLY_WIDTH,
            cwidth=_SUPPLY_WIDTH,
        )

    layout.pin(first.ports["a"], "a")
    layout.pin(second.ports["y"], "y")
    layout.pin(first.ports["vdd"], "vdd")
    layout.pin(first.ports["vss"], "vss")
