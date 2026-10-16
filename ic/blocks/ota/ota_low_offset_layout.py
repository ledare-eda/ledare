"""Layout generator for ota_low_offset: the five-transistor OTA with its
input pair and its load each drawn as a cross-coupled quad."""

from __future__ import annotations

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_pb2 import OtaParams
from ic.ledare.layout.layout import Layout, layout, tap


@layout(schematic=ota)
def ota_low_offset_layout(p: OtaParams, layout: Layout) -> None:
    """The input pair and the load each as a cross-coupled quad, in mirror
    image about a vertical axis, as the preamplifier draws its pair: two
    rows each, `M1 M2` and `M2 M1` on each side, so that each transistor
    has a quarter of its fingers in each of four places whose centre is the
    middle of its quad, and a gradient in either direction changes both of
    a pair alike. The load in a well with a tap row on each side, so that
    both of its rows are within sky130A's latch-up distance of a tap, and
    alike in what is beside them; then a substrate tap row, which keeps
    the pair within that distance of a tap too, and away from the well's
    edge. The tail and the bias transistor below, as in the base OTA. See
    README.md for the layout that these rows stand for, and what the rows
    can't draw of it.
    """
    layout.rows(
        tap("vdd"),
        "M3 M4 | M3 M4",
        "M4 M3 | M4 M3",
        tap("vdd"),
        tap("vss"),
        "M1 M2 | M1 M2",
        "M2 M1 | M2 M1",
        "M5 M6 | M6 M5",
        tap("vss"),
    )
