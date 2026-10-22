"""The current mirror's routing, drawn: the same construction as draw_mirror.

The output collects the iout drains on m2 in the channel above the tap; the
vss sources strap down to the rail, and the iin sd contacts strap to their gate
bars, which one m1 bus joins.
"""

from __future__ import annotations

from ic.blocks.current_mirror.current_mirror import current_mirror
from ic.blocks.current_mirror.current_mirror_layout import place_mirror
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParams
from ic.ledare.layout.layout import Layout, layout
from ic.ledare.layout.routing.pictures import Drawn, draw, expand, parse

ROUTING = """
mirror [ vss.sd ↓ @vss             iin.sd+g @iin             ]  # M2 M1 M2
           iout.sd ↓ ━━━━━━━━━━━━@iout━━━━━━━━━━━━ iout.sd ↓
ground [───────────────────────── vss ─────────────────────────]
"""


def draw_mirror_picture(layout: Layout, *, dummies: int = 0) -> Drawn:
    native = place_mirror(layout, dummies=dummies)
    expansion = expand(parse(ROUTING), native, name="mirror")
    return draw(layout, expansion, native)


@layout(schematic=current_mirror)
def current_mirror_picture_layout(p: CurrentMirrorParams, layout: Layout) -> None:
    """The authored mirror, routed from its picture."""
    draw_mirror_picture(layout)
