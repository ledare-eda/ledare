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

With the dummy switches (`dummy_switches`), the rows put MD11 at the PMOS
row's ends, beyond M11, and MD3 and MD4 at the precharge row's, stepped
onto M3's and M4's drains, and LATCH_DUMMY_SWITCHES, INPUT_DUMMY_SWITCHES
and FEEDBACK_DUMMY_SWITCHES route them: K and L jog on the line below
`low` to E and H, which drop between the input pair and its tail to MD3's
and MD4's clkb gates, and clk rises on the axis to m4, which runs out to C
and D, up to MD11's clk gates; clk's pin is that m4 run (README.md, "Dummy
switches").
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

# As LATCH, INPUT and FEEDBACK, with the dummy switches (`dummy_switches`).
LATCH_DUMMY_SWITCHES = """
            V  O  F                  C K          E N                     P H          L D                  G  Q  W
vdd_top     •━━━━━━━━[•────────────────────────────────────── vdd ──────────────────────────────────────•]━━━━━━━━•
            ║                          ╔═════════════════════@clkb═════════════════════╗                          ║
latch_p     ║        [ vdd.sd↑         ║                                               ║                 ]        ║  # MD11 M11 M9 | M10 M11 MD11
            ║  •━━━━━[━━━━━━━━━━━━━━━━━║━━━━━━━━━━━•━outp.sd↑     outn.sd↑━•━━━━━━━━━━━║━━━━━━━━━━━━━━━━━]━━━━━•  ║
            ║  ║     [  tail2.sd↑ ━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━ tail2.sd↑  ]     ║  ║
            ║  ║     [                 ║            outn.g           outp.g            ║                 ]     ║  ║
gates       ║  ║              clk.g↓ • • clkb.g↓       │               │       clkb.g↓ • • clk.g↓              ║  ║
high        ║  ║                     ║ ║            •━━•               •━━•            ║ ║                     ║  ║
            ║  ║                     ║ ║            ║                     ║            ║ ║                     ║  ║
low         ║  ║                     ║ ║ outn.g↑ •━━•                     •━━• outp.g↑ ║ ║                     ║  ║
            ║  ║                     ║ •━━━━━━━━━━•                         •━━━━━━━━━━• ║                     ║  ║
            ║  ║@ •━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━• fn.g↑   fp.g↑ •━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━• @║  ║
latch_n     ║  •━━║━━[━━━━━━━━━━━━━━━║━━•━━━━━━━━━║━ outp.sd↓     outn.sd↓ ━║━━━━━━━━━•━━║━━━━━━━━━━━━━━━]━━║━━•  ║  # M7 M5 | M6 M8
            ║     ║  [ vss.sd↓       ║            ║                         ║            ║               ]  ║     ║
vss         ║     ║  [ ──────────────║────────────║────────── vss ──────────║────────────║────────────── ]  ║     ║
"""

INPUT_DUMMY_SWITCHES = """
            V     F                  C            E                         H            D                  G     W
            ║     ║                  ║            ║                         ║            ║                  ║     ║
input       ║     •━━[━━━━•━━━━━━━━━━║━━━ fn.sd↑  ║       vss.sd↑ @vss      ║  fp.sd↑ ━━━║━━━━━━━━━━•━━━━]━━•     ║  # M1 M0 | M0 M2
            ║     ║  [  tail1.sd↑ ━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━ tail1.sd↑  ]  ║     ║@
            ║     ║  [               ║            ║          clk.g          ║            ║               ]  ║     ║
            ║     ║    @inp ━━━━━━━━━║━━━• inp.g↓ ║            │            ║ inn.g↓ •━━━║━━━━━━━━━ @inn    ║     ║
            ║     ║                  ║            • clkb.g↑    │    clkb.g↑ •            ║                  ║     ║
            ║     ║                  •┅┅┅┅┅┅┅┅@clk┅┅┅┅┅┅┅┅┅┅┅┅┅•┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•                  ║     ║
            ║     ║                                            │                                            ║     ║
precharge   ║     ║  [                                       clk.g                                       ]  ║     ║  # MD3 ~ M3 | M4 ~ MD4
            ║     •━━[━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━ fn.sd↓   fp.sd↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━]━━•     ║
            ║        [ vdd.sd↓                                                                           ]        ║
vdd_bottom  •━━━━━━━━[•────────────────────────────────────── vdd ──────────────────────────────────────•]━━━━━━━━•
"""

# FEEDBACK, seven columns wider between O and T and between U and Q, as the
# stages with the dummy switches are (double_tail_layout_test checks it).
# One crossing for both, LATCH and INPUT widened to it with blank columns,
# draws the same plain layouts, but renames the orders that their draw
# completes, by the columns that they stand at.
FEEDBACK_DUMMY_SWITCHES = """
               O                              T     N                     P     U                              Q
high           •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┳┅◦   •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┳┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
               ║                              ┇                                 ┇                              ║
low            •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•   ◦┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
"""

# The two sides are mirror images. The crossing, between `high` and `low`,
# is its own image turned half a turn, which holds its ends at nothing as
# each other's images, so that each output's m4 passes under its own side's
# clkb riser on both lines (README.md, "The picture's crossing").
SYMMETRY = (
    mirror_x(fn="fp", inp="inn", outp="outn", V="W", O="Q", F="G", K="L", N="P"),
    half_turn(outp="outn", O="Q", N="P", within=("high", "low")),
)


# As SYMMETRY, with the dummy switches' clock risers C and D.
SYMMETRY_DUMMY_SWITCHES = (
    mirror_x(
        fn="fp", inp="inn", outp="outn", V="W", O="Q", F="G", K="L", N="P", C="D", E="H"
    ),
    half_turn(outp="outn", O="Q", N="P", within=("high", "low")),
)


def routing(dummy_switches: bool = False) -> Picture:
    """The stages stacked, with the feedback's crossing over them; with
    `dummy_switches`, the pictures that route them."""
    if dummy_switches:
        return overlay(
            parse(stack(LATCH_DUMMY_SWITCHES, INPUT_DUMMY_SWITCHES)),
            parse(FEEDBACK_DUMMY_SWITCHES, horizontal="m4", vertical="m3"),
        )
    return overlay(
        parse(stack(LATCH, INPUT)),
        parse(FEEDBACK, horizontal="m4", vertical="m3"),
    )


def place_double_tail(layout: Layout, dummy_switches: bool = False) -> NativeRows:
    """The two stages' rows, which the pictures route, and the authored
    construction (`route_authored`), as near as the rules let
    them: their gaps are auto, which each lowering widens to the room that
    its routing needs, top to bottom the upper supply's, the latch's
    feedback, the lower output collectors', the integrating nodes' and the
    tail's, the inputs' pins' and the precharge switches'
    (`Layout.native_rows` gives the rows as drawn)."""
    latch_p, precharge = (
        ("MD11 M11 M9 | M10 M11 MD11", "MD3 ~ M3 | M4 ~ MD4")
        if dummy_switches
        else ("M11 M9 | M10 M11", "M3 | M4")
    )
    return layout.place_rows(
        tap("vdd", name="vdd_top"),
        row(latch_p, name="latch_p", sd="up"),
        row("M7 M5 | M6 M8", name="latch_n", sd="down"),
        tap("vss", name="vss"),
        row("M1 M0 | M0 M2", name="input", sd="up"),
        row(precharge, name="precharge", sd="down"),
        tap("vdd", name="vdd_bottom"),
    )


def draw_double_tail(p: DoubleTailParameters, layout: Layout) -> Drawn:
    """Place the rows and route them from the pictures."""
    dummy_switches = p.HasField("dummy_switches")
    native = place_double_tail(layout, dummy_switches)
    expansion = expand(
        routing(dummy_switches),
        native,
        name="double_tail",
        symmetry=SYMMETRY_DUMMY_SWITCHES if dummy_switches else SYMMETRY,
    )
    return draw(layout, expansion, native)


def draw_authored(p: DoubleTailParameters, layout: Layout) -> AuthoredDoubleTail:
    """Place the rows that the pictures route, and route and lower the
    authored construction on them (`route_authored`)."""
    dummy_switches = p.HasField("dummy_switches")
    return route_authored(
        layout, place_double_tail(layout, dummy_switches), dummy_switches
    )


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
