"""Layout generator for the CMOS inverter."""

from __future__ import annotations

from ic.blocks.inverter.inverter import inverter
from ic.blocks.inverter.inverter_pb2 import InverterParams
from ic.ledare.layout.layout import Layout, layout


@layout(schematic=inverter)
def inverter_layout(p: InverterParams, layout: Layout) -> None:
    """The PMOS above the NMOS, each next to the tap of its bulk."""
    layout.rows(
        """
        tap vdd
        MP
        MN
        tap vss
        """
    )
