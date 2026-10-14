"""Layout generator for the CMOS inverter."""

from __future__ import annotations

from ic.blocks.inverter.inverter import inverter
from ic.blocks.inverter.inverter_pb2 import InverterParams
from ic.ledare.layout.layout import (
    Layout,
    c_route,
    evaluate_bbox,
    layout,
    straight_route,
)


@layout(schematic=inverter)
def inverter_layout(p: InverterParams, layout: Layout) -> None:
    """The PMOS above the NMOS, gates joined on the left and drains on the
    right; each source is tied to its bulk ring."""
    g = layout.glayout
    mn = layout.top << layout.mosfet("MN")
    mp = layout.top << layout.mosfet("MP")
    # Room between the bulk rings for the gate and drain routes.
    gap = g.util_max_metal_seperation() + 1.0
    mp.movey((evaluate_bbox(mn)[1] + evaluate_bbox(mp)[1]) / 2 + gap)

    layout.top << c_route(g, mn.ports["gate_W"], mp.ports["gate_W"])
    layout.top << c_route(g, mn.ports["drain_E"], mp.ports["drain_E"])
    for device in (mn, mp):
        layout.top << straight_route(
            g, device.ports["source_W"], device.ports["tie_W_top_met_E"]
        )

    layout.pin(mn.ports["gate_W"], "a")
    layout.pin(mn.ports["drain_E"], "y")
    layout.pin(mn.ports["tie_S_top_met_S"], "vss")
    layout.pin(mp.ports["tie_N_top_met_N"], "vdd")
