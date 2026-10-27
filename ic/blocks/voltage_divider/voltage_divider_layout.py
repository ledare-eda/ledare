"""The voltage divider's layout: its unit resistors in one row of
resistors, placed natively (`place_divider`), routed from a picture of its
chain, UNITS2_1 or UNITS2_2.

The row, `chain`, holds the units in the order of the chain, R0 at the
left, above the substrate tap whose rail is their body, each turned over or
not so that it meets the next at the end they share (`turned`): the last
unit is upright, its ground end at the bottom, above the rail, and an
even chain turns the first unit over. In the picture, a terminal's label
on the row's first line is at its unit's top, and one on a line below the
spacer at its bottom.

Neighbouring units' terminals that meet are joined by an m1 run between
their labels. The pins are m3, which a parent's `Layout.connect` can join,
as its via's pad fits them, where it fits no m1 run at a unit's head:
`vin`'s and `vss`'s are straps (`↕`) beside the row, outside its brackets
so that they stand over no unit, from the bottom edge to the top, `vin`'s
left of it, joined by an m1 run from the first unit's free
terminal, and `vss`'s right of it, joined by one from the last unit's end
and fed on m2 from a via at the rail's end; `out`'s is a column from
a via on the joint between the legs to the nearer edge, the top for 2 + 1
and the bottom, across the rail, for 2 + 2. The schematic declares no edge
for them: the authored construction beside this, which draws the same
schematic, keeps its m1 pins at the heads, which `finish` would refuse
for a port whose edge they don't reach (decisions/blocks.md, "The
divider's pins are m3, which a parent's connect can join").

A picture names the units by the schematic's names, so each draws one
chain: UNITS2_1 the parameter files' two units above the output and one
below, and UNITS2_2 the two and two of `voltage_divider_units2_2`, the
targets' chains. `routing` refuses another by name. The authored
construction, in voltage_divider_authored_layout.py, draws a chain of any
length, but no target or variant can select it: it is Ledare's small
example of authored routing on passive terminals, which scratch code may
draw, and a sweep that names it with `--layout=` after its file, for all
of its variants (decisions/blocks.md, "The voltage divider's layout is its
picture, ...").
"""

from __future__ import annotations

from collections.abc import Sequence

from ic.blocks.voltage_divider.voltage_divider import voltage_divider
from ic.blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows, layout, resistors
from ic.ledare.layout.routing.pictures import Drawn, Picture, draw, expand, parse

# Two units above the output and one below, R1 turned over: R0.b and R1.a
# meet at the bottom (T), R1.b and R2.a at the top, where `out`'s column
# (O) rises from a via on their joint to the top edge; `vin`'s strap (A)
# is joined to R0.a, at the top, and `vss`'s (S) to R2.b, at the bottom,
# and fed on m2 from a via at the rail's end.
UNITS2_1 = """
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

# Two units above the output and two below, R0 and R2 turned over: R0.b
# and R1.a meet at the top (T), R2.b and R3.a at the top (B), and R1.b
# and R2.a at the bottom, where `out`'s column (O) falls from a via on
# their joint, across the rail, to the bottom edge; `vin`'s strap (A) is
# joined to R0.a, at the bottom, and `vss`'s (S) to R3.b, at the bottom,
# and fed on m2 from a via at the rail's end.
UNITS2_2 = """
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


def routing(p: VoltageDividerParameters) -> Picture:
    """The picture of the parameters' chain; another chain is refused by
    name, before placement."""
    chain = (p.top_units, p.bottom_units)
    if chain == (2, 1):
        return parse(UNITS2_1)
    if chain == (2, 2):
        return parse(UNITS2_2)
    raise LayoutError(
        "the divider's pictures draw the chains of its targets, 2 + 1 units "
        "(UNITS2_1, the parameter files') and 2 + 2 (UNITS2_2, "
        f"voltage_divider_units2_2's), but the parameters' is {chain[0]} + "
        f"{chain[1]}: draw a picture of it, as a picture names each unit. The "
        "authored construction (voltage_divider_authored_layout) draws any "
        "chain, but no variant selects it: scratch code draws it, and a sweep, "
        "for all of its variants, given --layout=ic.blocks.voltage_divider."
        "voltage_divider_authored_layout:voltage_divider_authored_layout "
        "after its file"
    )


def draw_divider(p: VoltageDividerParameters, layout: Layout) -> Drawn:
    """Place the row (`place_divider`) and route it from the picture of the
    parameters' chain (`routing`)."""
    picture = routing(p)
    native = place_divider(p, layout)
    return draw(layout, expand(picture, native, name="voltage_divider"), native)


@layout(schematic=voltage_divider)
def voltage_divider_layout(p: VoltageDividerParameters, layout: Layout) -> None:
    """The units in one row, each meeting the next at the end they share,
    routed from the picture of the chain; pins on m3."""
    draw_divider(p, layout)
