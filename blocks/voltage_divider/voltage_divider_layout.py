"""The voltage divider's layout: its unit resistors in one row of
resistors, placed natively (`place_divider`), routed from a picture of its
chain on its PDK (`routing`).

The row, `chain`, holds the units in the order of the chain, R0 at the
left, above the substrate tap whose rail is their body, each turned over or
not so that it meets the next at the end they share (`turned`): the last
unit is upright, its ground end at the bottom, above the rail, and an
even chain turns the first unit over. In the picture, a terminal's label
on the row's first line is at its unit's top, and one on a line below the
spacer at its bottom.

The pins are m3, which a parent's `Layout.connect` can join, as its via's
pad fits them, where it fits no m1 run at a unit's head: `vin`'s and
`vss`'s are straps (`↕`) beside the row, outside its brackets so that they
stand over no unit, from the bottom edge to the top, `vin`'s left of it,
joined to the first unit's free terminal, and `vss`'s right of it, joined
to the last unit's end and fed on m2 from a via at the rail's end; `out`'s
is a column from a via on the joint between the legs to the nearer edge,
the top for 2 + 1 and the bottom, across the rail, for 2 + 2. The schematic
declares no edge for them: the authored construction, which the
parameters may choose and which draws the same schematic, keeps its m1
pins at the heads, which `finish` would refuse for a port whose edge they
don't reach (decisions/blocks.md, "The divider's pins are m3, which a
parent's connect can join").

How the chain's current leaves each head differs by PDK (decisions/
blocks.md, "On GF180MCU, each head that the divider's chain leaves is left
by two landings, ..."). On sky130A, whose limits its current is well within,
neighbouring units' terminals that meet are joined by an m1 run between
their labels, and the straps by m1 runs to a via on each (UNITS2_1_SKY130A,
UNITS2_2_SKY130A). On gf180mcuD, whose limits at 125 C an m1 run at its
least width, or one cut, falls short of, each head is left by two vias,
one each side of its label, that land on it, a cut of via1 each, and the
chain runs on m2 (UNITS2_1_GF180MCUD, UNITS2_2_GF180MCUD): an overlay joins
each head's two landings over its label on m2 (HEADS2_1_GF180MCUD, ...),
as the label stands between them, and another joins vin's and vss's heads'
on m3 too (ENDS2_1_GF180MCUD, ...), whose landings rise to the straps,
so that each of their stacks is a cut of via2 in parallel. The parameters
state the width of the chain's wires from m2 up (`wire_width`, `width` in
`techniques`).

What the two overlays say, the edit tools, which check one picture at a
time, can't keep: moving an ENDS picture's via off its landing, onto the
HEADS picture's m2 beside it, cuts the m3 run off that landing, or moves
the second via2 onto the joint, so that a strap's whole current passes one
via2 again, about 1.42 of its limit. The block's picture test pins those
moves as unchecked (framework_tests/voltage_divider_picture_test.py),
and the electromigration test and the golden catch the drawing; after an
edit of one of them, make the same edit in the others.

A picture names the units by the schematic's names, so each draws one
chain: UNITS2_1_* the parameter files' two units above the output and one
below, and UNITS2_2_* the two and two of `voltage_divider_units2_2`, the
targets' chains. `routing` refuses another by name. Where the parameters
choose it (`routing: AUTHORED`), the layout draws the authored
construction instead (`draw_authored`; voltage_divider_authored_layout.py),
which draws a chain of any length: Ledare's small example of authored
routing on passive terminals, which the variants voltage_divider_authored
and voltage_divider_units2_2_authored choose (decisions/blocks.md, "The
voltage divider's layout is its picture, ...").
"""

from __future__ import annotations

from collections.abc import Collection, Sequence

from blocks.voltage_divider.voltage_divider import voltage_divider
from blocks.voltage_divider.voltage_divider_authored_layout import (
    DividerRouting,
    route_authored,
)
from blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ledare import units as lengths
from ledare.layout.layout import Layout, LayoutError, NativeRows, layout, resistors
from ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    Stated,
    draw,
    expand,
    overlay,
    parse,
    width,
)

# sky130A's: two units above the output and one below, R1 turned over:
# R0.b and R1.a meet at the bottom (T), R1.b and R2.a at the top, where
# `out`'s column (O) rises from a via on their joint to the top edge;
# `vin`'s strap (A) is joined to R0.a, at the top, and `vss`'s (S) to
# R2.b, at the bottom, and fed on m2 from a via at the rail's end.
UNITS2_1_SKY130A = """
         A         T         O               S
top      ↑                   ↑               ↑
         ║@vin↕              ║@out      @vss↕║
chain    •──[─R0.a    R1.b ──•── R2.a     ]  ║
         ║  [                             ]  ║
         ║  [ R0.b ── R1.a       R2.b ────]──•
         ║  [                             ]  ║
         ║  [─────── vss ────────────────•]━━•
         ║                                   ║
bottom   ↓                                   ↓
"""

# sky130A's: two units above the output and two below, R0 and R2 turned
# over: R0.b and R1.a meet at the top (T), R2.b and R3.a at the top (B),
# and R1.b and R2.a at the bottom, where `out`'s column (O) falls from a
# via on their joint, across the rail, to the bottom edge; `vin`'s strap
# (A) is joined to R0.a, at the bottom, and `vss`'s (S) to R3.b, at the
# bottom, and fed on m2 from a via at the rail's end.
UNITS2_2_SKY130A = """
         A         T         O         B              S
top      ↑                                            ↑
         ║@vin↕                                  @vss↕║
chain    ║  [ R0.b ── R1.a       R2.b ─── R3.a     ]  ║
         ║  [                                      ]  ║
         •──[─R0.a    R1.b ──•── R2.a     R3.b ────]──•
         ║  [                ║                     ]  ║
         ║  [─────── vss ────║────────────────────•]━━•
         ║                   ║@out                    ║
bottom   ↓                   ↓                        ↓
"""

# gf180mcuD's: the chain of UNITS2_1_SKY130A, each head left by two
# landings, one each side of its label, and the chain on m2: R0.b's and
# R1.a's join at the bottom (T), R1.b's and R2.a's at the top through the
# via of `out`'s column (O); `vin`'s strap (A) meets R0.a's landings on m3,
# at a tee, and `vss`'s (S) R2.b's.
UNITS2_1_GF180MCUD = """
         A           T            O                 S
top      ↑                        ↑                 ↑
         ║@vin↕                   ║@out        @vss↕║
chain    ╠═══[═•R0.a•  •R1.b•━━━━━•━━━━━•R2.a•  ]   ║
         ║   [                                  ]   ║
         ║   [ •R0.b•━━•R1.a•           •R2.b•══]═══╣
         ║   [                                  ]   ║
         ║   [─────── vss ─────────────────────•]━━━•
         ║                                          ║
bottom   ↓                                          ↓
"""

# Over UNITS2_1_GF180MCUD: each head's two landings joined on m2, over its
# label, which stands between them, so that the two cuts of via1 share its
# current and their pads stand together on its terminal.
HEADS2_1_GF180MCUD = """

chain          •━━━━•  •━━━━•           •━━━━•

               •━━━━•  •━━━━•           •━━━━•
"""

# Over both: R0.a's and R2.b's landings, which rise to m3, joined on m3
# too, so that each of their stacks is a cut of via2 that shares the
# current, rather than one via2 at the strap.
ENDS2_1_GF180MCUD = """

chain          •════•

                                        •════•
"""

# gf180mcuD's: the chain of UNITS2_2_SKY130A, each head left by two
# landings, and the chain on m2: R0.b's and R1.a's join at the top (T),
# R2.b's and R3.a's at the top (B), and R1.b's and R2.a's at the bottom,
# through the via of `out`'s column (O); `vin`'s strap (A) meets R0.a's
# landings on m3, at a tee, and `vss`'s (S) R3.b's.
UNITS2_2_GF180MCUD = """
         A           T          O         B            S
top      ↑                                             ↑
         ║@vin↕                                   @vss↕║
chain    ║   [ •R0.b•━━•R1.a•       •R2.b•━━•R3.a• ]   ║
         ║   [                                     ]   ║
         ╠═══[═•R0.a•  •R1.b•━━━•━━━•R2.a•  •R3.b•═]═══╣
         ║   [                  ║                  ]   ║
         ║   [─────── vss ──────║─────────────────•]━━━•
         ║                      ║@out                  ║
bottom   ↓                      ↓                      ↓
"""

# Over UNITS2_2_GF180MCUD: each head's two landings joined on m2, over its
# label.
HEADS2_2_GF180MCUD = """

chain          •━━━━•  •━━━━•       •━━━━•  •━━━━•

               •━━━━•  •━━━━•       •━━━━•  •━━━━•
"""

# Over both: R0.a's and R3.b's landings joined on m3 too.
ENDS2_2_GF180MCUD = """

chain

               •════•                       •════•
"""


def units(p: VoltageDividerParameters) -> list[str]:
    """The unit resistors in the order of the chain, from vin to vss, as
    the schematic names them."""
    return [f"R{k}" for k in range(p.top_units + p.bottom_units)]


def turned(names: Sequence[str]) -> tuple[str, ...]:
    """The units turned over: every other one, so that each meets the next
    at the end they share, and the last upright, its ground end at the
    bottom, above the tap's rail; an even chain turns the first."""
    return tuple(names[len(names) % 2 :: 2])


def place_divider(p: VoltageDividerParameters, layout: Layout) -> NativeRows:
    """The units in one row of resistors, `chain`, in the order of the
    chain, above their tap."""
    names = units(p)
    return layout.place_rows(
        resistors(" ".join(names), name="chain", flipped=turned(names))
    )


def routing(p: VoltageDividerParameters, pdk: str) -> Picture:
    """The picture of the parameters' chain on ``pdk``; another chain, or
    another PDK, is refused by name, before placement."""
    chain = (p.top_units, p.bottom_units)
    if pdk not in ("gf180mcuD", "sky130A"):
        raise LayoutError(
            f"the divider's pictures are drawn for gf180mcuD and sky130A, not {pdk}"
        )
    if chain == (2, 1) and pdk == "gf180mcuD":
        return overlay(
            overlay(parse(UNITS2_1_GF180MCUD), parse(HEADS2_1_GF180MCUD)),
            parse(ENDS2_1_GF180MCUD),
        )
    if chain == (2, 2) and pdk == "gf180mcuD":
        return overlay(
            overlay(parse(UNITS2_2_GF180MCUD), parse(HEADS2_2_GF180MCUD)),
            parse(ENDS2_2_GF180MCUD),
        )
    if chain == (2, 1):
        return parse(UNITS2_1_SKY130A)
    if chain == (2, 2):
        return parse(UNITS2_2_SKY130A)
    raise LayoutError(
        "the divider's pictures draw the chains of its targets, 2 + 1 units "
        "(UNITS2_1_*, the parameter files') and 2 + 2 (UNITS2_2_*, "
        f"voltage_divider_units2_2's), but the parameters' is {chain[0]} + "
        f"{chain[1]}: draw a picture of it, as a picture names each unit, or "
        "choose the authored construction (routing: AUTHORED), which draws "
        "any chain"
    )


def techniques(
    p: VoltageDividerParameters, pdk: str, chain: Collection[str]
) -> tuple[Stated, ...]:
    """The width of the chain's wires from m2 up, which the parameters state
    (`wire_width`); none, each layer's least, where they don't. `chain` is
    the chain's nets, the schematic's: every net of the divider is on the
    chain (voltage_divider.star). On gf180mcuD the width sizes each of
    them; on sky130A the joints between units are m1, which a width doesn't
    size, so it sizes the straps, `out`'s column and the rail's feed."""
    if not p.HasField("wire_width"):
        return ()
    nm = lengths.length_nm(p.wire_width)
    if nm <= 0:
        raise LayoutError(f"wire_width is {nm} nm; unset, it is the least")
    drawn = chain if pdk == "gf180mcuD" else ["out", "vin", "vss"]
    return (width(tuple(sorted(drawn)), nm),)


def draw_divider(p: VoltageDividerParameters, layout: Layout) -> Drawn:
    """Place the row (`place_divider`) and route it from the picture of the
    parameters' chain on the layout's PDK (`routing`), its wires as wide as
    the parameters state (`techniques`)."""
    pdk = layout.pdk.name
    picture = routing(p, pdk)
    native = place_divider(p, layout)
    chain = layout.schematic.module.netlist.nets
    expansion = expand(
        picture, native, name="voltage_divider", techniques=techniques(p, pdk, chain)
    )
    return draw(layout, expansion, native)


def draw_authored(p: VoltageDividerParameters, layout: Layout) -> DividerRouting:
    """Place the units and join them by the authored construction
    (voltage_divider_authored_layout.py), turned as the pictures turn them
    (`turned`): on sky130A on m1, its pins at the units' heads; on gf180mcuD
    on m2 from two landings on each head, the output's and the ground's
    pins on m2."""
    names = units(p)
    return route_authored(p, layout, names, turned(names))


@layout(schematic=voltage_divider)
def voltage_divider_layout(p: VoltageDividerParameters, layout: Layout) -> None:
    """The units in one row, each meeting the next at the end they share,
    routed from the picture of the chain on the PDK, its pins on m3; or,
    where the parameters choose it (`routing`), by the authored
    construction. A routing that the layout doesn't know, which an open
    enum reads from an unknown number, is refused by its number; the
    schematic's host refuses it first, as it reads the whole message for
    the script's `p()`."""
    if p.routing == VoltageDividerParameters.AUTHORED:
        draw_authored(p, layout)
    elif p.routing == VoltageDividerParameters.PICTURES:
        draw_divider(p, layout)
    else:
        raise LayoutError(
            f"routing {p.routing} is no routing that the divider's layout draws: "
            "PICTURES or AUTHORED"
        )
