"""A matched pair and a row below it, for the tests of what keeps metal off
the pair's gates: the same metal (`same_metal`) and the keep-off of
unrelated conductors, which routing/lowering's matched_gates_test lowers
and same_metal_test and subcell_gates_test finish, on graphs kept as text
on these rows (testdata/matched_free.txtpb and matched_fixed.txtpb, IR
fixtures edited by hand)."""

from __future__ import annotations

import functools
from collections.abc import Callable, Sequence

from ledare import units
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.rows.taps.tap_distance_testing import fixture_pdk
from ledare.layout.stick.cases import case_drawing
from ledare.layout.stick.frontend import part_pb2
from ledare.pdk import pdk as pdks
from ledare.pdk import pdk_pb2
from ledare.schematic.intents import Intent
from ledare.schematic.schematic import Block, Netlist, ground, inout

# A preset of the matched group's intents (ledare.schematic.intents).
Match = Callable[[tuple[str, ...]], Sequence[Intent]]


def block(
    pdk: pdks.Pdk,
    match: Match,
    name: str,
    fourth: bool = False,
    groups: Sequence[tuple[str, ...]] = (),
) -> Block:
    """M1 and M2, diodes of two fingers each, a group matched by ``match``,
    and M3, a diode of one finger, whose net, x, is no terminal of either.
    Their fingers are 1 um long, so that a column fits between two gates on
    gf180mcuD, over a contact, and on sky130A doesn't. Where ``fourth``,
    M4, a diode of c like the pair's, is a third member of the group, which
    no drawing here draws: a subcell that draws the rows draws part of the
    group (subcell_gates_test, a split group). Where ``groups`` are given,
    each is a group matched by ``match`` instead."""
    core = pdk.device_class("core")
    pair = core.nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M1", pair, d="a", g="a", s="vss", b="vss")
    netlist.add("M2", pair, d="b", g="b", s="vss", b="vss")
    netlist.add(
        "M3", core.nmos(w=units.um(2), l=units.um(1)), d="x", g="x", s="vss", b="vss"
    )
    ports = [inout("a"), inout("b"), inout("x"), ground("vss")]
    if fourth:
        netlist.add("M4", pair, d="c", g="c", s="vss", b="vss")
        ports.append(inout("c"))
    default = ("M1", "M2", "M4") if fourth else ("M1", "M2")
    for group in groups or (default,):
        netlist.add_intents(*match(group))
    return netlist.build(name, ports)


@functools.cache
def drawn_cuts_pdk(pdk_name: str) -> pdks.Pdk:
    """`fixture_pdk`'s, and on sky130A as a PDK that holds no figure for a
    matched device's cuts draws them, as its li at TCONOVLP's figure, 0.41
    um wide, reaches over the edges of gates 1 um long (decisions/rows.md,
    "A matched device's contacts are enclosed by the PDK's figure on every
    side, ..."), where the metal that the routing keeps off them is the
    subject."""
    pdk = fixture_pdk(pdk_name)
    if pdk_name != "sky130A":
        return pdk
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk.descriptor)
    descriptor.signoff.matched_cuts.Clear()
    descriptor.signoff.matched_cuts.unchecked.reason = "drawn as any other's"
    return pdks.Pdk(descriptor)


# The pair, a tap of vss right below it, and M3 1 um below the tap, as a
# diagram of rows alone, both gaps pinned, as a lowering may widen neither.
_ROWS = """layout(
    frames = [
        frame(
            columns = [left_end(pair, vss, lower), right_end(pair, vss, lower)],
            rows = [
                pair := row("M1 M2", sd = "down"),
                vss := rail("vss"),
                lower := row("M3", sd = "up"),
            ],
        ),
    ],
    statements = [exact_gap(pair, vss, 0), exact_gap(vss, lower, 1000)],
)
"""


def placed(
    pdk: pdks.Pdk,
    match: Match,
    name: str,
    part: part_pb2.Part | None = None,
    fourth: bool = False,
    groups: Sequence[tuple[str, ...]] = (),
) -> tuple[Layout, NativeRows]:
    """`block`'s rows on ``pdk``: the pair, a tap of vss right below it, and
    M3 1 um below the tap, placed from a diagram of rows alone, as the
    drawing step places them (`case_drawing.rows`); drawn as the subcell of
    ``part``'s own drawing,
    where given, as subcell_gates_test draws them; of the block with M4,
    which they don't draw, where ``fourth``, and of ``groups`` where given."""
    layout = Layout(block(pdk, match, name, fourth, groups), pdk, part=part)
    native = case_drawing.rows(layout, "matched_pair_case.stk", text=_ROWS)
    return layout, native
