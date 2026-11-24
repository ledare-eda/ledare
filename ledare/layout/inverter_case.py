"""An inverter on native rows, routed from a graph kept as text, for
Ledare's tests that need a finished cell of transistors: a schematic's MP
and MN (any sizes, of one finger each), d on y, g on a, s and b on vdd and
vss, whose ports a, y, vdd and vss declare no edge.

`draw_inverter` places the PMOS above the NMOS, each beside the tap of its
bulk, and routes them from `ROUTING` (testdata/inverter.txtpb): a's and
y's pins from the gates and the drains up to the top edge, and vdd's and
vss's straps from the bottom edge to the top, landed on their rails, so
that a parent's `Layout.connect` joins any of them, over m3 and m4, which
both leave open (`Layout.leave_open`). `draw_stage` routes them from
`STAGE` (testdata/stage.txtpb), a's pin down to the bottom edge instead,
and y's the whole of its column, from the NMOS's drain, below the gates,
up to the top edge, for a schematic that says that a parent joins a at
the bottom edge and y at the top. Each graph is the same on every PDK and
at every size of one finger; each file's comment sketches it.
"""

from __future__ import annotations

from pathlib import Path

from ledare.layout.layout import Layout, NativeRows, single_cuts
from ledare.layout.routing import graph_texts
from ledare.layout.stick.cases import case_drawing

_TESTDATA = Path(__file__).parent / "testdata"

# The gates strap on m1 to one via between the rows, from which a steps
# left on m2 to its column, up to the top edge. The drains join on y's
# column, which goes on up to the top edge. Each source straps on m1 to
# the rail of its tap, and each supply's strap, from the bottom edge to
# the top, lands on its rail beyond the tap's bracket, on the rail's m1
# taken on to it.
ROUTING = _TESTDATA / "inverter.txtpb"

# The inverter's, but a's pin from the gates down to the bottom edge, and
# y's the whole of its column, from the NMOS's drain, below the gates,
# through the PMOS's drain to the top edge, rather than its top wire alone.
STAGE = _TESTDATA / "stage.txtpb"


# The inverter's rows, as a diagram of rows alone.
_ROWS = """layout(
    frames = [
        frame(
            columns = [left_end(vdd, pmos, nmos, vss), right_end(vdd, pmos, nmos, vss)],
            rows = [
                vdd := rail("vdd"),
                pmos := row("MP", sd = "up"),
                nmos := row("MN", sd = "down"),
                vss := rail("vss"),
            ],
        ),
    ],
)
"""


def place_inverter(layout: Layout) -> NativeRows:
    """The inverter's rows: vdd's tap, MP, MN and vss's tap, from the top,
    their gaps auto, placed from a diagram of rows alone, as the drawing
    step places them (`case_drawing.rows`). On gf180mcuD, vdd's connections keep single cuts, as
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
    return case_drawing.rows(layout, "inverter_case.stk", text=_ROWS)


def draw_inverter(layout: Layout) -> NativeRows:
    """The inverter's rows, routed from `ROUTING`, leaving m3 and m4 open
    (`_open`)."""
    native = place_inverter(layout)
    _open(layout)
    graph_texts.drawn(layout, ROUTING)
    return native


def _open(layout: Layout) -> None:
    """Leaves m3 and m4 open, where a parent routes its wires on m4 over
    the cell and lands its vias on the pins on m3 (`Layout.leave_open`)."""
    layout.leave_open(
        "m3", "m4", why="a parent routes over it on m4 and lands on its pins on m3"
    )


def draw_stage(layout: Layout) -> NativeRows:
    """The inverter's rows, routed from `STAGE`: a's pin from the gates to
    the bottom edge, and y's the whole of its column, from the NMOS's drain,
    below the gates, to the top edge, so that a stage's output and another
    stage's input, side by side, overlap between the first's NMOS drain
    and the second's gates; leaving m3 and m4 open (`_open`)."""
    native = place_inverter(layout)
    _open(layout)
    graph_texts.drawn(layout, STAGE)
    return native
