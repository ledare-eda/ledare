"""Layout generator for the CMOS inverter, routed from its picture."""

from __future__ import annotations

from ic.blocks.inverter.inverter import inverter
from ic.blocks.inverter.inverter_pb2 import InverterParameters
from ic.ledare.layout.layout import (
    Gap,
    Layout,
    NativeRows,
    at_least,
    auto,
    layout,
    row,
    tap,
)
from ic.ledare.layout.routing.pictures import draw, expand, parse

# The gates strap on m1 to one via between the rows, from which a steps
# left on m2, under vdd's strap, to its pin (A), up to the top edge. The
# drains join on y's column (Y), which goes on up to the top edge as its
# pin. So a parent joins both at the top, with vdd's strap between them.
# Each source straps on m1 to the rail of its tap, and each supply's strap
# (V for vdd, W for vss), from the bottom edge to the top, lands on its
# rail. The rails span only the rows, and the straps stand a column's pitch
# from y's column, on the drains, beyond the rails' ends but for vdd's on
# gf180mcuD, so each lands beyond its tap's bracket, on the rail's m1
# taken on to it (pictures.md, "Landings on a rail"). The rails go on to
# the left and right edges, to meet a neighbour's.
ROUTING = """
                A     V            Y         W
top             ↑     ↑            ↑         ↑
                ║@a   ║@vdd↕       ║@y  @vss↕║
vdd          ←──║─────•─[─ vdd ────║─────────║─]→
pmos          [ ║     ║ vdd.sd↑    ║         ║ ]  # MP
              [ ║     ║      y.sd↓ •         ║ ]
              [ ║     ║  a.g       ║         ║ ]
                ║     ║   │        ║         ║
                •━━━━━║━━━•        ║         ║
                      ║   │        ║         ║
nmos          [       ║  a.g       ║         ║ ]  # MN
              [       ║      y.sd↓ •         ║ ]
              [       ║ vss.sd↓              ║ ]
vss          ←[───────║── vss ─────────────]─•──→
                      ║                      ║
bottom                ↓                      ↓
"""


# ROUTING with a well tap between the rows, its rail landing on vdd's
# strap, so that the PMOS has a tap on each side: where the parameters ask
# for it (`well_tap_between_rows`), for a PMOS too wide for its one tap row
# to hold within the PDK's tap distance, as inverter_x3's on sky130A
# (decisions/blocks.md, "The inverter draws a well tap between its rows
# where its parameters ask, ..."). The PMOS's gates strap on m1 to a via
# above the well tap, from which an m2 column crosses the well tap's rail
# to the via below, to which the NMOS's gates strap, as a join's straps
# are m1, the rail's layer, and can't cross it. From there a steps left on
# m2 to its column, as in ROUTING, which crosses the rail on m3: so a's pin
# reaches down to the NMOS's gates, and the buffer's stages join over as
# wide a range of second stages as with ROUTING. The well tap's rail goes
# on to the left and right edges, as the others do.
WELL_TAP = """
                A     V            Y         W
top             ↑     ↑            ↑         ↑
                ║@a   ║@vdd↕       ║@y  @vss↕║
vdd          ←──║─────•─[─ vdd ────║─────────║─]→
pmos          [ ║     ║ vdd.sd↑    ║         ║ ]  # MP
              [ ║     ║      y.sd↓ •         ║ ]
              [ ║     ║  a.g       ║         ║ ]
                ║     ║   │        ║         ║
                ║     ║   •        ║         ║
                ║     ║   ┃        ║         ║
well         ←──║─────•─[─┃─ vdd ──║─────────║─]→
                ║     ║   ┃        ║         ║
                •━━━━━║━━━•        ║         ║
                      ║   │        ║         ║
nmos          [       ║  a.g       ║         ║ ]  # MN
              [       ║      y.sd↓ •         ║ ]
              [       ║ vss.sd↓              ║ ]
vss          ←[───────║── vss ─────────────]─•──→
                      ║                      ║
bottom                ↓                      ↓
"""


# ROUTING's rows' gaps, top to bottom, auto but on gf180mcuD, where the
# PMOS stands at least 180 nm below its tap, 20 nm more than the rules ask,
# which the buffer needs and no lowering of the inverter derives: in a
# wide NMOS, the drain's via, which y's column pulls up, pushes the gates'
# via up (by 20 nm at 4.95 times the parameters' widths), and with it the
# bottom of a's pin; the 20 nm keep the buffer's stages' pins overlapping
# for a second stage up to 4.95 times as wide as the first
# (decisions/blocks.md, "Inverter"), rather than 4.9. Elsewhere the routing
# fits as near as the rules let the rows be, and WELL_TAP's rows are all
# `auto`: no stage that the buffer joins draws them on gf180mcuD.
_GAPS: dict[str, list[Gap]] = {"gf180mcuD": [at_least(180), auto, auto]}


def place_inverter(p: InverterParameters, layout: Layout) -> NativeRows:
    """The PMOS above the NMOS, each beside the tap of its bulk, and with
    `well_tap_between_rows` a well tap between them as well, which
    WELL_TAP routes, where ROUTING routes the others."""
    if p.well_tap_between_rows:
        return layout.place_rows(
            tap("vdd", name="vdd"),
            row("MP", name="pmos", sd="up"),
            tap("vdd", name="well"),
            row("MN", name="nmos", sd="down"),
            tap("vss", name="vss"),
        )
    return layout.place_rows(
        tap("vdd", name="vdd"),
        row("MP", name="pmos", sd="up"),
        row("MN", name="nmos", sd="down"),
        tap("vss", name="vss"),
        gaps=_GAPS.get(layout.pdk.name, ()),
    )


@layout(schematic=inverter)
def inverter_layout(p: InverterParameters, layout: Layout) -> None:
    """The PMOS above the NMOS, each beside the tap of its bulk, with a
    well tap between them as well where the parameters ask for it, drawn so
    that a parent may abut it on the left and right."""
    native = place_inverter(p, layout)
    picture = WELL_TAP if p.well_tap_between_rows else ROUTING
    layout.abut("left", "right")
    draw(layout, expand(parse(picture), native, name="inverter"), native)
