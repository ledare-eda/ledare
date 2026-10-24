"""Interleaved current mirror, routed from its picture."""

from __future__ import annotations

from ic.blocks.current_mirror.current_mirror import current_mirror
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParams
from ic.ledare.layout.layout import Layout, layout, row, tap
from ic.ledare.layout.routing.pictures import draw, expand, parse

# The output collects the iout drains above the tap; vss sources strap down
# to the rail, and iin sd contacts strap to their gate bars on one m1 bus.
ROUTING = """
mirror [  vss.sd↓ @vss             iin.sd+g @iin             ]  # M2 M1 M2
            iout.sd↓ ━━━━━━━━━━━━@iout━━━━━━━━━━━━ iout.sd↓
ground [───────────────────────── vss ─────────────────────────]
"""


@layout(schematic=current_mirror)
def current_mirror_layout(p: CurrentMirrorParams, layout: Layout) -> None:
    """Keep both device centroids in the middle; route from the picture.

    M2's fingers must split evenly between its two places. The 2 um channel
    reserves space for the output collector on both PDKs.
    """
    native = layout.place_rows(
        row("M2 M1 M2", name="mirror", sd="down"),
        tap("vss", name="ground"),
        gaps=[2000],
    )
    draw(layout, expand(parse(ROUTING), native, name="mirror"), native)
