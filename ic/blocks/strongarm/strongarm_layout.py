"""Layout generator for the StrongARM comparator."""

from __future__ import annotations

from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParams
from ic.ledare.layout.layout import Layout, layout


@layout(schematic=strongarm)
def strongarm_layout(p: StrongArmParams, layout: Layout) -> None:
    """The two sides of the comparator in mirror image about a vertical
    axis, so that their nets have the same parasitics: the PMOS reset
    switches and latch at the top, in the well of the supply's tap, and
    the NMOS latch, input pair and tail below, above the ground's tap.
    """
    layout.rows(
        """
        tap vdd
        M7 M5 | M6 M8
        M9    | M10
        M3    | M4
        M1    | M2
        M0    | M0
        tap vss
        """
    )
