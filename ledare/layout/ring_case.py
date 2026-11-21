"""A transistor in guard rings (`ring(...)`), on rows of the tests' own:
`nmos` and `pmos`, each of two fingers, its drain stated forward-biased
or on its second ring's net where asked; and `place`, its row between
the ring's two tap rows, in a second ring of the other region's taps
where asked. latchup_test reads them, and the routing pictures'
ring_cases.py routes them.

The blocks are the tests' own, not a block's, as the layout and its tests
don't depend on blocks.
"""

from __future__ import annotations

from ledare import units
from ledare.layout.layout import Layout, NativeRows, ring, row, tap
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.intents import ForwardBiased
from ledare.schematic.schematic import Block, Netlist, ground, inout, supply


def nmos(pdk: pdk_lib.Pdk, stated: bool = False, double: bool = False) -> Block:
    """An NMOS of two fingers 1 um wide, from a to vss, gated by g; where
    `stated`, its drain stated forward-biased, as a pad's would be; where
    `double`, its drain on vdd, which its second ring is on, in place of a."""
    core = pdk.device_class("core")
    m1 = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    netlist.add("M1", m1, d="vdd" if double else "a", g="g", s="vss", b="vss")
    if stated:
        netlist.add_intents(ForwardBiased("M1", "d", _WHY))
    name = "double_nmos" if double else "marked_nmos" if stated else "ringed_nmos"
    drain = supply("vdd") if double else inout("a")
    return netlist.build(name, [drain, inout("g"), ground("vss")])


def pmos(pdk: pdk_lib.Pdk, stated: bool = False, double: bool = False) -> Block:
    """A PMOS of two fingers 1 um wide, from a to vdd, gated by g; where
    `stated`, its drain stated forward-biased; where `double`, its drain
    on vss, which its second ring is on, in place of a."""
    core = pdk.device_class("core")
    m1 = core.pmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    netlist.add("M1", m1, d="vss" if double else "a", g="g", s="vdd", b="vdd")
    if stated:
        netlist.add_intents(ForwardBiased("M1", "d", _WHY))
    name = "double_pmos" if double else "marked_pmos" if stated else "ringed_pmos"
    drain = ground("vss") if double else inout("a")
    return netlist.build(name, [drain, inout("g"), supply("vdd")])


# The fixtures' reason for their statements.
_WHY = "a test's: a pad drives a beyond the supplies"


def place(
    layout: Layout, bulk: str, *, butted: bool = False, outer: str = ""
) -> NativeRows:
    """M1's row, `butted` where asked, between the tap rows of `bulk`,
    ringtop and bottom, which ring it (`guard`); where `outer` names a
    net, in a second ring of its taps, otop and obot (`second`)."""
    rows = ring(
        tap(bulk, name="ringtop"),
        row("M1", name="row", sd="down", butted=butted),
        tap(bulk, name="bottom"),
        name="guard",
    )
    if outer:
        rows = ring(
            tap(outer, name="otop"),
            *rows,
            tap(outer, name="obot"),
            name="second",
        )
    return layout.place_rows(*rows)
