"""Interleaved current mirror, routed from its picture: ROUTING, or with
dummies at its row's ends ROUTING_DUMMIED."""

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


# With dummies at the row's ends (`dummies`): the row ends on iout, M2's
# drains, so the dummies' gates, on vss, are straps up to a vss tap row
# above it (`vss.g↑`), as below it their straps would cross iout's
# collector; and vss is a strap over the cell's height beyond the rows'
# ends (W), which joins the two tap rows' rails, its pin.
ROUTING_DUMMIED = """
                                                                  W
top                                                               ↑
                                                                  ║
upper  [───────────────────────── vss ─────────────────────────]──•
                                                                  ║
mirror [  vss.sd↓ vss.g↑           iin.sd+g @iin             ]    ║  # M2 M1 M2
            iout.sd↓ ━━━━━━━━━━━━@iout━━━━━━━━━━━━ iout.sd↓       ║
ground [───────────────────────── vss ─────────────────────────]──•
                                                                  ║@vss↕
bottom                                                            ↓
"""


def place_mirror(layout: Layout, dummies: int = 0) -> NativeRows:
    """The M2 M1 M2 row over its tap, which keeps both devices' centroids in
    the middle. M2's fingers must split evenly between its two places. The
    gap is auto: the lowering widens it to the output collector's channel,
    670 nm on gf180mcuD and 470 nm on sky130A at the parameter files'
    sizes (`Layout.native_rows` gives the rows as drawn). With `dummies`,
    that many at each of the row's ends, under a second tap row
    (ROUTING_DUMMIED)."""
    if not dummies:
        return layout.place_rows(
            row("M2 M1 M2", name="mirror", sd="down"),
            tap("vss", name="ground"),
        )
    return layout.place_rows(
        tap("vss", name="upper"),
        row("M2 M1 M2", name="mirror", sd="down", dummies=dummies),
        tap("vss", name="ground"),
    )


@layout(schematic=current_mirror)
def current_mirror_layout(p: CurrentMirrorParameters, layout: Layout) -> None:
    """Place the row (`place_mirror`) and route it from the picture, the
    second where the parameters ask for dummies."""
    native = place_mirror(layout, p.dummies)
    picture = ROUTING_DUMMIED if p.dummies else ROUTING
    draw(layout, expand(parse(picture), native, name="mirror"), native)
