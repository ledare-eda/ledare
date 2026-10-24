"""Layout generator for the CMOS inverter, routed from its picture."""

from __future__ import annotations

from ic.blocks.inverter.inverter import inverter
from ic.blocks.inverter.inverter_pb2 import InverterParams
from ic.ledare.layout.layout import Layout, layout, row, tap
from ic.ledare.layout.routing.pictures import draw, expand, parse

# The gates strap on m1 to one via between the rows, from which a steps
# left on m2, under vdd's strap, to its pin (A), up to the top edge. The
# drains join on y's column (Y), which goes on up to the top edge as its
# pin. So a parent joins both at the top, with vdd's strap between them.
# Each source straps on m1 to the rail of its tap, and is fed on m2 to its
# supply's strap (V for vdd, W for vss), from the bottom edge to the top.
# The straps can't land on the rails: those span only the rows, and a
# picture lands a column on a rail only beyond the row's straps to it,
# not yet on the rail taken on to the cell's edge
# (proposals/routing_pictures.md, gap 2). The rails go on to the left and
# right edges, to meet a neighbour's.
ROUTING = """
                A     V            Y         W
top             ↑     ↑            ↑         ↑
                ║@a   ║@vdd↕       ║@y  @vss↕║
vdd          ←[─║─────║── vdd ─────║─────────║─]→
pmos          [ ║     ║ vdd.sd↑    ║         ║ ]  # MP
              [ ║     ║      y.sd↓ •         ║ ]
              [ ║     •━━• vdd.sd↓ ║         ║ ]
              [ ║     ║  a.g       ║         ║ ]
                ║     ║   │        ║         ║
                •━━━━━║━━━•        ║         ║
                      ║   │        ║         ║
nmos          [       ║  a.g       ║         ║ ]  # MN
              [       ║ vss.sd↑ •━━║━━━━━━━━━• ]
              [       ║      y.sd↓ •         ║ ]
              [       ║ vss.sd↓              ║ ]
vss          ←[───────║── vss ───────────────║─]→
                      ║                      ║
bottom                ↓                      ↓
"""


@layout(schematic=inverter)
def inverter_layout(p: InverterParams, layout: Layout) -> None:
    """The PMOS above the NMOS, each beside the tap of its bulk, drawn so
    that a parent may abut it on the left and right.

    The NMOS row stands 200 nm above its tap: on sky130A, whose NMOS is
    0.84 um wide, its drain's via needs the room below its source's (150 nm
    isn't enough). With the two vias the other way up, sky130A needs no
    gap, but gf180mcuD's NMOS can't hold them with 0, 200 or 400 nm.
    """
    native = layout.place_rows(
        tap("vdd", name="vdd"),
        row("MP", name="pmos", sd="up"),
        row("MN", name="nmos", sd="down"),
        tap("vss", name="vss"),
        gaps=[0, 0, 200],
    )
    layout.abut("left", "right")
    draw(layout, expand(parse(ROUTING), native, name="inverter"), native)
