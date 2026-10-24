"""Layout generator for the buffer."""

from __future__ import annotations

from ic.blocks.buffer.buffer import buffer
from ic.blocks.buffer.buffer_pb2 import BufferParameters
from ic.blocks.inverter.inverter_layout import inverter_layout
from ic.ledare.layout.layout import Layout, layout


@layout(schematic=buffer)
def buffer_layout(p: BufferParameters, layout: Layout) -> None:
    """The inverters side by side, the second to the right of the first,
    joined by wires across their pins: from the bottom up, ground, the
    input, the node between them, the output and the supply."""
    layout.side_by_side(
        layout.instance("X1", inverter_layout),
        layout.instance("X2", inverter_layout),
    )
    for net in ("vss", "a", "mid", "y", "vdd"):
        layout.connect(net)
