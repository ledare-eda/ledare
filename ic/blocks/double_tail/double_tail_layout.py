"""The double tail's layout: its two stages' rows, routed from their pictures.

The rows (`place_double_tail`): the latch stage at the top, its tail M11 at
the ends of the PMOS latch's row, then the NMOS latch and the switches;
below the ground's tap row, the input pair with its tail M0 between its
halves, and the precharge switches. The authored construction that the
pictures were drawn from routes the same rows (`route_authored`, in
double_tail_authored_layout.py), kept as the authored routing API's example
of routes that depend on the parameters, which the layout draws where the
parameters choose it (`routing: AUTHORED`), as the variant
double_tail_authored does (`draw_authored`).

The pictures: LATCH and INPUT are the two stages, stacked, so that their
columns line up and the inter-stage trunks F and G continue from one into
the other. FEEDBACK is the m4 crossing of the latch's feedback, drawn over
the latch's lines `high` and `low`: where its vias meet the latch's, they
stack. outp crosses on `low` to its gates' spine P, and outn on `high` to
N; each also runs on the other line from its trunk, turning at T and U, and
on to an end at nothing (◦), which the crossing's half turn holds, so that
each output's m4 passes under its own side's clkb riser on both lines.

Columns: V and W the vdd trunks, O and Q the outputs' trunks, F and G the
inter-stage trunks, K and L the clkb risers to the m3 bar above latch_p, N
and P the latch's gates' spines, T and U the m4 turns.
"""

from __future__ import annotations

from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_authored_layout import (
    AuthoredDoubleTail,
    route_authored,
)
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows, layout, row, tap
from ic.ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    draw,
    expand,
    half_turn,
    mirror_x,
    overlay,
    parse,
    stack,
)

LATCH = """
            V  O  F                       K  N                     P  L                       G  Q  W
vdd_top     •━━━━━━━━[•─────────────────────────────── vdd ───────────────────────────────•]━━━━━━━━•
            ║                             ╔═══════════@clkb═══════════╗                             ║
latch_p     ║        [ vdd.sd↑            ║                           ║                    ]        ║  # M11 M9 | M10 M11
            ║  •━━━━━[━━━━━━━━━━━━━━━━━━━━║━•━outp.sd↑     outn.sd↑━•━║━━━━━━━━━━━━━━━━━━━━]━━━━━•  ║
            ║  ║     [  tail2.sd↑ ━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━ tail2.sd↑  ]     ║  ║
            ║  ║     [                    ║  outn.g           outp.g  ║                    ]     ║  ║
            ║  ║                  clkb.g↓ •     │               │     • clkb.g↓                  ║  ║
high        ║  ║                             •━━•               •━━•                             ║  ║
            ║  ║                             ║                     ║                             ║  ║
low         ║  ║                  outn.g↑ •━━•                     •━━• outp.g↑                  ║  ║
            ║  ║@ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• fn.g↑   fp.g↑ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• @║  ║
latch_n     ║  •━━║━━[━━━━━━━━━•━━━━━━ outp.sd↓                   outn.sd↓ ━━━━━━•━━━━━━━━━]━━║━━•  ║  # M7 M5 | M6 M8
            ║     ║  [ vss.sd↓                                                             ]  ║     ║
vss         ║     ║  [ ─────────────────────────────── vss ─────────────────────────────── ]  ║     ║
"""

INPUT = """
            V     F                                                                           G     W
            ║     ║                                                                           ║     ║
input       ║     •━━[━━━━•━━━━━━━ fn.sd↑          vss.sd↑ @vss         fp.sd↑ ━━━━━━━•━━━━]━━•     ║  # M1 M0 | M0 M2
            ║     ║  [  tail1.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ tail1.sd↑  ]  ║     ║@
            ║     ║  [                                clk.g                                ]  ║     ║
            ║     ║    @inp ━━━━━━━━• inp.g↓            │@clk        inn.g↓ •━━━━━━━━ @inn    ║     ║
precharge   ║     ║  [                                clk.g                                ]  ║     ║  # M3 | M4
            ║     •━━[━━━━━━━━━━━━━━━━━━━━━━━━━• fn.sd↓   fp.sd↓ •━━━━━━━━━━━━━━━━━━━━━━━━━]━━•     ║
            ║        [ vdd.sd↓                                                             ]        ║
vdd_bottom  •━━━━━━━━[•─────────────────────────────── vdd ───────────────────────────────•]━━━━━━━━•
"""

FEEDBACK = """
               O                       T     N                     P     U                       Q
high           •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┳┅◦   •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┳┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
               ║                       ┇                                 ┇                       ║
low            •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•   ◦┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
"""

# The two sides are mirror images. The crossing, between `high` and `low`,
# is its own image turned half a turn, which holds its ends at nothing as
# each other's images, so that each output's m4 passes under its own side's
# clkb riser on both lines (README.md, "The picture's crossing").
SYMMETRY = (
    mirror_x(fn="fp", inp="inn", outp="outn", V="W", O="Q", F="G", K="L", N="P"),
    half_turn(outp="outn", O="Q", N="P", within=("high", "low")),
)


def routing() -> Picture:
    """The stages stacked, with the feedback's crossing over them."""
    return overlay(
        parse(stack(LATCH, INPUT)), parse(FEEDBACK, horizontal="m4", vertical="m3")
    )


def place_double_tail(layout: Layout) -> NativeRows:
    """The two stages' rows, which the pictures route, and the authored
    construction (`route_authored`), as near as the rules let
    them: their gaps are auto, which each lowering widens to the room that
    its routing needs, top to bottom the upper supply's, the latch's
    feedback, the lower output collectors', the integrating nodes' and the
    tail's, the inputs' pins' and the precharge switches'
    (`Layout.native_rows` gives the rows as drawn)."""
    return layout.place_rows(
        tap("vdd", name="vdd_top"),
        row("M11 M9 | M10 M11", name="latch_p", sd="up"),
        row("M7 M5 | M6 M8", name="latch_n", sd="down"),
        tap("vss", name="vss"),
        row("M1 M0 | M0 M2", name="input", sd="up"),
        row("M3 | M4", name="precharge", sd="down"),
        tap("vdd", name="vdd_bottom"),
    )


def draw_double_tail(p: DoubleTailParameters, layout: Layout) -> Drawn:
    """Place the rows and route them from the pictures."""
    native = place_double_tail(layout)
    expansion = expand(routing(), native, name="double_tail", symmetry=SYMMETRY)
    return draw(layout, expansion, native)


def draw_authored(p: DoubleTailParameters, layout: Layout) -> AuthoredDoubleTail:
    """Place the rows that the pictures route, and route and lower the
    authored construction on them (`route_authored`)."""
    return route_authored(layout, place_double_tail(layout))


@layout(schematic=double_tail)
def double_tail_layout(p: DoubleTailParameters, layout: Layout) -> None:
    """The two stages' rows in mirror image about a vertical axis, routed
    from LATCH and INPUT stacked, with FEEDBACK's crossing over them, or,
    where the parameters choose it (`routing`), by the authored
    construction."""
    if p.routing == DoubleTailParameters.AUTHORED:
        draw_authored(p, layout)
    elif p.routing == DoubleTailParameters.PICTURES:
        draw_double_tail(p, layout)
    else:
        raise LayoutError(
            f"routing {p.routing} is no routing that the double tail's layout "
            "draws: PICTURES or AUTHORED"
        )
