"""The double tail's routing, drawn in three pictures.

LATCH and INPUT are the two stages, stacked: their columns line up, and the
inter-stage trunks F and G continue from one into the other. FEEDBACK is the
m4 crossing of the latch's feedback, drawn over the latch's lines `high` and
`low`: where its vias meet the latch's, they stack. FEEDBACK_DIRECT is the
direct alternative, without the balancing turns.

Columns: V and W the paired vdd trunks, O and Q the outer output trunks, F and
G the inter-stage trunks, K and L the clkb risers to the m3 bar above
latch_p, N and P the feedback gate spines, T and U the m4 turns.
"""

from __future__ import annotations

from typing import Literal

from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_authored_layout import place_double_tail
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParams
from ic.ledare.layout.layout import Layout, LayoutError, layout
from ic.ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    draw,
    expand,
    mirror_x,
    overlay,
    parse,
    stack,
)

Feedback = Literal["balanced", "direct"]

LATCH = """
            V  O  F                       K  N                     P  L                       G  Q  W
vdd_top     •━━━━━━━━[•─────────────────────────────── vdd ───────────────────────────────•]━━━━━━━━•
            ║                             ╔═══════════@clkb═══════════╗                             ║
latch_p     ║        [ vdd.sd↑            ║                           ║                    ]        ║  # M11 M9 | M10 M11
            ║  •━━━━━[━━━━━━━━━━━━━━━━━━━━║━• outp.sd↑     outn.sd↑ •━║━━━━━━━━━━━━━━━━━━━━]━━━━━•  ║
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
               O                        T    N                     P    U                        Q
high           •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┓    •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┳┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
               ║                        ┇                               ┇                        ║
low            •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•    ┗┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
"""

FEEDBACK_DIRECT = """
               O                             N                     P                             Q
high           ║                             •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
               ║                                                                                 ║
low            •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•                             ║
"""

SYMMETRY = mirror_x(fn="fp", inp="inn", outp="outn", V="W", O="Q", F="G", K="L", N="P")


def routing(feedback: Feedback = "balanced") -> Picture:
    """The stages stacked, with the feedback crossing that ``feedback``
    names over them."""
    crossing = FEEDBACK if feedback == "balanced" else FEEDBACK_DIRECT
    return overlay(
        parse(stack(LATCH, INPUT)), parse(crossing, horizontal="m4", vertical="m3")
    )


def draw_double_tail_picture(
    p: DoubleTailParams,
    layout: Layout,
    *,
    feedback: Feedback = "balanced",
) -> Drawn:
    if p.input_pair == DoubleTailParams.CROSS_COUPLED_QUAD:
        raise LayoutError("the drawn double tail has the plain input pair")
    native = place_double_tail(layout)
    expansion = expand(
        routing(feedback), native, name="double_tail", symmetry=[SYMMETRY]
    )
    return draw(layout, expansion, native)


@layout(schematic=double_tail)
def double_tail_picture_layout(p: DoubleTailParams, layout: Layout) -> None:
    """The balanced double tail, routed from its pictures."""
    draw_double_tail_picture(p, layout)


@layout(schematic=double_tail)
def double_tail_picture_direct_layout(p: DoubleTailParams, layout: Layout) -> None:
    """The direct-feedback alternative, routed from its pictures."""
    draw_double_tail_picture(p, layout, feedback="direct")
