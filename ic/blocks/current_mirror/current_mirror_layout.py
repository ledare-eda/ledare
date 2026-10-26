"""Interleaved current mirror, routed from its picture."""

from __future__ import annotations

from ic.blocks.current_mirror.current_mirror import current_mirror
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParameters
from ic.ledare.layout.layout import Layout, NativeRows, layout, row, tap
from ic.ledare.layout.routing.pictures import draw, expand, parse

# The output collects the iout drains above the tap; vss sources strap down
# to the rail, and iin sd contacts strap to their gate bars on one m1 bus.
ROUTING = """
mirror [  vss.sd↓ @vss             iin.sd+g @iin             ]  # M2 M1 M2
            iout.sd↓ ━━━━━━━━━━━━@iout━━━━━━━━━━━━ iout.sd↓
ground [───────────────────────── vss ─────────────────────────]
"""


def place_mirror(layout: Layout) -> NativeRows:
    """The M2 M1 M2 row over its tap, which keeps both devices' centroids in
    the middle. M2's fingers must split evenly between its two places. The
    gap is auto: the lowering widens it to the output collector's channel,
    670 nm on gf180mcuD and 470 nm on sky130A at the parameter files'
    sizes (`Layout.native_rows` gives the rows as drawn)."""
    return layout.place_rows(
        row("M2 M1 M2", name="mirror", sd="down"),
        tap("vss", name="ground"),
    )


@layout(schematic=current_mirror)
def current_mirror_layout(p: CurrentMirrorParameters, layout: Layout) -> None:
    """Place the row (`place_mirror`) and route it from the picture."""
    native = place_mirror(layout)
    draw(layout, expand(parse(ROUTING), native, name="mirror"), native)
