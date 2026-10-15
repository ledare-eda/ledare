"""Layout generator for the preamplifier."""

from __future__ import annotations

from ic.blocks.preamp.preamp import preamp
from ic.blocks.preamp.preamp_pb2 import PreampParams
from ic.ledare.layout.layout import Layout, layout


@layout(schematic=preamp)
def preamp_layout(p: PreampParams, layout: Layout) -> None:
    """The input pair as a cross-coupled quad, in mirror image about a
    vertical axis: two rows, `M1 M2` and `M2 M1` on each side, so that each
    of M1 and M2 has a quarter of its fingers in each of four places whose
    centre is the middle of the quad, and a gradient across the quad in
    either direction changes both alike. The loads are above the quad, in
    the well of the supply's tap, and the tail and the bias transistor below
    it, the tail's halves sharing their source on the axis.

    The inputs and outputs have terminals on both sides of the axis, so the
    rows route each on each side and join the two sides above the rows,
    where each pair crosses the axis on four tracks of its own, the
    outputs' nested inside the inputs'; see README.md.
    """
    layout.rows(
        """
        tap vdd
        M3 | M4
        M1 M2 | M1 M2
        M2 M1 | M2 M1
        M5 M0 | M0 M5
        tap vss
        """
    )
