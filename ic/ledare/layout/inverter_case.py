"""An inverter on native rows, routed from a picture, for Ledare's tests
that need a finished cell of transistors: a schematic's MP and MN (any
sizes, of one finger each), d on y, g on a, s and b on vdd and vss, whose
ports a, y, vdd and vss declare no edge.

`draw_inverter` places the PMOS above the NMOS, each beside the tap of its
bulk, and routes them from `ROUTING`: a's and y's pins from the gates and
the drains up to the top edge, and vdd's and vss's straps from the bottom
edge to the top, landed on their rails, so that a parent's
`Layout.connect` joins any of them, over m3 and m4, which both leave open
(`Layout.leave_open`). `draw_stage` routes them from
`STAGE`, a's pin down to the bottom edge instead, and y's the whole of its
column, from the NMOS's drain, below the gates, up to the top edge, for a
schematic that says that a parent joins a at the bottom edge and y at the
top.
"""

from __future__ import annotations

from ic.ledare.layout.layout import Layout, NativeRows, row, single_cuts, tap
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
# y's the whole of its column (↕), from the NMOS's drain, below the gates,
# through the PMOS's drain to the top edge, rather than its top wire alone.
STAGE = """
                A     V            Y         W
top                   ↑            ↑         ↑
                      ║@vdd↕       ║@y↕ @vss↕║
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
    their gaps auto. On gf180mcuD, vdd's connections keep single cuts, as
    the inverter block's do there: the lowering can't prove two cuts' pads
    at vdd's landing and at y's access on the PMOS apart, and with vdd's
    one cut, y's hold two."""
    if layout.pdk.name == "gf180mcuD":
        layout.state(
            single_cuts(
                "vdd",
                why=(
                    "the supply's landing and the output's access on the PMOS "
                    "stand too near for the lowering to prove two cuts' pads "
                    "apart on both: with vdd's one cut, y's vias hold two"
                ),
            )
        )
    return layout.place_rows(
        tap("vdd", name="vdd"),
        row("MP", name="pmos", sd="up"),
        row("MN", name="nmos", sd="down"),
        tap("vss", name="vss"),
    )


def draw_inverter(layout: Layout) -> NativeRows:
    """The inverter's rows, routed from `ROUTING`, leaving m3 and m4 open
    (`_open`)."""
    native = place_inverter(layout)
    _open(layout)
    draw(layout, expand(parse(ROUTING), native, name="inverter"), native)
    return native


def _open(layout: Layout) -> None:
    """Leaves m3 and m4 open, where a parent's `Layout.connect` runs its
    wires over the cell and lands its vias on the pins
    (`Layout.leave_open`)."""
    layout.leave_open(
        "m3", "m4", why="a parent's connect joins its pins from m4, over it"
    )


def draw_stage(layout: Layout) -> NativeRows:
    """The inverter's rows, routed from `STAGE`: a's pin from the gates to
    the bottom edge, and y's the whole of its column, from the NMOS's drain,
    below the gates, to the top edge, so that a stage's output and another
    stage's input, side by side, overlap between the first's NMOS drain
    and the second's gates; leaving m3 and m4 open (`_open`)."""
    native = place_inverter(layout)
    _open(layout)
    draw(layout, expand(parse(STAGE), native, name="stage"), native)
    return native
