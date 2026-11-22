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
from ledare.layout.layout import Layout, NativeRows, row, tap
from ledare.layout.stick.frontend import part_pb2
from ledare.layout.taps.tap_distance_testing import fixture_pdk
from ledare.pdk import pdk as pdks
from ledare.pdk import pdk_pb2
from ledare.schematic.intents import Intent
from ledare.schematic.schematic import Block, Netlist, ground, inout

# A preset of the matched group's intents (ledare.schematic.intents).
Match = Callable[[tuple[str, ...]], Sequence[Intent]]


def block(pdk: pdks.Pdk, match: Match, name: str) -> Block:
    """M1 and M2, diodes of two fingers each, a group matched by ``match``,
    and M3, a diode of one finger, whose net, x, is no terminal of either.
    Their fingers are 1 um long, so that a column fits between two gates on
    gf180mcuD, over a contact, and on sky130A doesn't."""
    core = pdk.device_class("core")
    pair = core.nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M1", pair, d="a", g="a", s="vss", b="vss")
    netlist.add("M2", pair, d="b", g="b", s="vss", b="vss")
    netlist.add(
        "M3", core.nmos(w=units.um(2), l=units.um(1)), d="x", g="x", s="vss", b="vss"
    )
    netlist.add_intents(*match(("M1", "M2")))
    ports = [inout("a"), inout("b"), inout("x"), ground("vss")]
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


def placed(
    pdk: pdks.Pdk, match: Match, name: str, part: part_pb2.Part | None = None
) -> tuple[Layout, NativeRows]:
    """`block`'s rows on ``pdk``: the pair, a tap of vss right below it, and
    M3 1 um below the tap; drawn as the subcell of ``part``'s own drawing,
    where given, as subcell_gates_test draws them."""
    layout = Layout(block(pdk, match, name), pdk, part=part)
    native = layout.place_rows(
        row("M1 M2", name="pair", sd="down"),
        tap("vss", name="vss"),
        row("M3", name="lower", sd="up"),
        gaps=[0, 1000],
    )
    return layout, native
