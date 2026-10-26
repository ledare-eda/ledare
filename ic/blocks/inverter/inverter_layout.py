"""Layout generator for the CMOS inverter, routed from its picture."""

from __future__ import annotations

from ic.blocks.inverter.inverter import inverter
from ic.blocks.inverter.inverter_pb2 import InverterParameters
from ic.ledare.layout.layout import Gap, Layout, at_least, auto, layout, row, tap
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


# The rows' gaps, top to bottom, auto but on gf180mcuD, where the PMOS
# stands at least 180 nm below its tap, 20 nm more than the rules ask,
# which the buffer needs and no lowering of the inverter derives: in a
# wide NMOS, the drain's via, which y's column pulls up, pushes the gates'
# via up (by 20 nm at 4.95 times the parameters' widths), and with it the
# bottom of a's pin; the 20 nm keep the buffer's stages' pins overlapping
# for a second stage up to 4.95 times as wide as the first
# (decisions/blocks.md, "Inverter"), rather than 4.9. Elsewhere the routing
# fits as near as the rules let the rows be.
_GAPS: dict[str, list[Gap]] = {"gf180mcuD": [at_least(180), auto, auto]}


@layout(schematic=inverter)
def inverter_layout(p: InverterParameters, layout: Layout) -> None:
    """The PMOS above the NMOS, each beside the tap of its bulk, drawn so
    that a parent may abut it on the left and right."""
    native = layout.place_rows(
        tap("vdd", name="vdd"),
        row("MP", name="pmos", sd="up"),
        row("MN", name="nmos", sd="down"),
        tap("vss", name="vss"),
        gaps=_GAPS.get(layout.pdk.name, ()),
    )
    layout.abut("left", "right")
    draw(layout, expand(parse(ROUTING), native, name="inverter"), native)
