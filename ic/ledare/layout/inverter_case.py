"""An inverter on native rows, routed from a picture, for Ledare's tests
that need a finished cell of transistors: a schematic's MP and MN (any
sizes, of one finger each), d on y, g on a, s and b on vdd and vss, whose
ports a, y, vdd and vss are joined anywhere.

`draw_inverter` places the PMOS above the NMOS, each beside the tap of its
bulk, and routes them from `ROUTING`: a's and y's pins from the gates and
the drains up to the top edge, and vdd's and vss's straps from the bottom
edge to the top, landed on their rails, so that a parent's
`Layout.connect` joins any of them. `draw_stage` routes them from
`STAGE`, a's pin down to the bottom edge instead, and y's from the NMOS's
drain, below the gates, up to the top edge, for a schematic that says
that a parent joins a at the bottom edge and y at the top.
"""

from __future__ import annotations

from ic.ledare.layout.layout import Layout, NativeRows, Rect, row, tap
from ic.ledare.layout.routing.pictures import draw, expand, parse

# The gates strap on m1 to one via between the rows, from which a steps
# left on m2 to its column (A), up to the top edge. The drains join on y's
# column (Y), which goes on up to the top edge. Each source straps on m1 to
# the rail of its tap, and each supply's strap (V for vdd, W for vss), from
# the bottom edge to the top, lands on its rail beyond the tap's bracket,
# on the rail's m1 taken on to it (pictures.md, "Landings on a rail").
ROUTING = """
                A     V            Y         W
top             ↑     ↑            ↑         ↑
                ║@a   ║@vdd↕       ║@y  @vss↕║
vdd             ║     •─[─ vdd ────║─────────║─]
pmos          [ ║     ║ vdd.sd↑    ║         ║ ]  # MP
              [ ║     ║      y.sd↓ •         ║ ]
              [ ║     ║  a.g       ║         ║ ]
                ║     ║   │        ║         ║
                •━━━━━║━━━•        ║         ║
                      ║   │        ║         ║
nmos          [       ║  a.g       ║         ║ ]  # MN
              [       ║      y.sd↓ •         ║ ]
              [       ║ vss.sd↓              ║ ]
vss           [───────║── vss ─────────────]─•
                      ║                      ║
bottom                ↓                      ↓
"""

# The inverter's, but a's pin from the gates down to the bottom edge, and
# y's column exported by `draw_stage` rather than by the picture, whose pin
# would be its top wire, from the PMOS's drain, above the gates.
STAGE = """
                A     V            Y         W
top                   ↑            ↑         ↑
                      ║@vdd↕       ║    @vss↕║
vdd                   •─[─ vdd ────║─────────║─]
pmos          [       ║ vdd.sd↑    ║         ║ ]  # MP
              [       ║      y.sd↓ •         ║ ]
              [       ║  a.g       ║         ║ ]
                      ║   │        ║         ║
                •━━━━━║━━━•        ║         ║
                ║     ║   │        ║         ║
nmos          [ ║     ║  a.g       ║         ║ ]  # MN
              [ ║     ║      y.sd↓ •         ║ ]
              [ ║     ║ vss.sd↓              ║ ]
vss           [─║─────║── vss ─────────────]─•
                ║@a   ║                      ║
bottom          ↓     ↓                      ↓
"""


def place_inverter(layout: Layout) -> NativeRows:
    """The inverter's rows: vdd's tap, MP, MN and vss's tap, from the top,
    their gaps auto."""
    return layout.place_rows(
        tap("vdd", name="vdd"),
        row("MP", name="pmos", sd="up"),
        row("MN", name="nmos", sd="down"),
        tap("vss", name="vss"),
    )


def draw_inverter(layout: Layout) -> NativeRows:
    """The inverter's rows, routed from `ROUTING`."""
    native = place_inverter(layout)
    draw(layout, expand(parse(ROUTING), native, name="inverter"), native)
    return native


def draw_stage(layout: Layout) -> NativeRows:
    """The inverter's rows, routed from `STAGE`: a's pin from the gates to
    the bottom edge, and y's the whole of its column, from the NMOS's drain,
    below the gates, to the top edge, so that a stage's output and another
    stage's input, side by side, overlap between the first's NMOS drain
    and the second's gates. The picture draws the column as two wires,
    joined at the PMOS's drain, and one wire of them would be its pin: the
    pin is a rectangle of "m3" drawn over both."""
    native = place_inverter(layout)
    draw(layout, expand(parse(STAGE), native, name="stage"), native)
    top = layout.cell.bbox.y1
    (column,) = [
        s.rect
        for s in layout.cell.shapes
        if (s.layer, s.net) == ("m3", "y") and s.rect.y1 == top
    ]
    wires = [
        s.rect
        for s in layout.cell.shapes
        if (s.layer, s.net) == ("m3", "y")
        and (s.rect.x0, s.rect.x1) == (column.x0, column.x1)
    ]
    rect = Rect(column.x0, min(r.y0 for r in wires), column.x1, top)
    layout.add("m3", rect, "y")
    layout.pin("y", "m3", rect)
    return native
