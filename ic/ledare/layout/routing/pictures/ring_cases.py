"""Guard rings around a row (`ring(...)`), drawn from routing pictures, on
rows of the tests' own: a transistor of two fingers, its sources at the
row's ends, between the ring's two tap rows, which its columns join at
their ends, its drain and gate routed out of the ring to pins at the top
edge, across the ring's top tap on m3, and its sources strapped down to
the ring's bottom tap:

- NMOS: an NMOS in a ring of the substrate's p+ taps on vss.
- PMOS: a PMOS in a ring of its n-well's n+ taps on vdd.
- NMOS_BUTTED, PMOS_BUTTED: the same, the row's sources butted to taps
  (`row(..., butted=True)`), which face the ring's columns.
- NMOS_SIDE, PMOS_SIDE: the drain routed out of the ring at its side
  instead, across its right column on m2, to a pin at the cell's right
  edge (SIDE).
- NMOS_MARKED, PMOS_MARKED: RING's, the drain stated forward-biased
  (`ForwardBiased`), which the layout marks by the PDK's layer for it
  (GF180MCU's Latchup_MK) over its run of diffusion; on a PDK that gives
  no second ring's figures.
- NMOS_DOUBLE, PMOS_DOUBLE: MARKED's in a second ring of the other
  region's taps (DOUBLE), an n-well's taps on vdd around the NMOS's ring,
  the substrate's on vss around the PMOS's, which the PDK's I/O latch-up
  rules ask around a marked diffusion (GF180MCU's IO.1 a2 and IO.3 a2),
  M1's drain on its net, whose column lands on its top tap. PDKs whose deck allows
  no hole in an n-well (`LayoutRules.nwell_hole_rule`) refuse the NMOS's
  (`Case.pdks`).

The blocks are the tests' own, not a block's, as routing and its tests
don't depend on blocks.
"""

from __future__ import annotations

import functools
from collections.abc import Callable
from dataclasses import dataclass

from ic.ledare import units
from ic.ledare.layout.layout import Layout, NativeRows, ring, row, tap
from ic.ledare.layout.routing.pictures import Picture, parse
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.intents import ForwardBiased
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout, supply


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


# M1's gates' via above the row, at its gates' middle, and its drain's
# contact below it, which a feed takes right to a's column; the sources
# strapped down to the ring's bottom tap's rail. The pins' columns cross
# the ring's top tap's rail on m3, and the bulk's lands on it.
RING = """
                    B           G               A
top                 ↑           ↑               ↑
                    ║@{n}       ║@g             ║@a
ringtop   [─────────•──── {n} ──║───────────────║───]
row       [                     •━━━ g.g↑       ║   ]  # M1
          [           {n}.sd↓                   ║   ]
                          a.sd↓ •━━━━━━━━━━━━━━━•
bottom    [──────────────── {n} ───────────────────]
"""


# As RING, but the drain's feed runs on right, out of the ring across its
# right column on m2, to a's pin at the cell's right edge.
SIDE = """
                    B           G
top                 ↑           ↑
                    ║@{n}       ║@g
ringtop   [─────────•──── {n} ──║───────────────────]
row       [                     •━━━ g.g↑           ]  # M1
          [           {n}.sd↓                       ]
                          a.sd↓ •━━━━━━━━━━━━━━━━━━━━━━━━@a━━━━→
bottom    [──────────────── {n} ───────────────────────]
"""


# As RING, in a second ring on the other net, {o}, which is M1's drain's
# too: the drain's column A lands on the second ring's top tap on its way
# down to the drain's feed, and the inner ring's bulk's column B crosses
# that tap to land on the inner ring's.
DOUBLE = """
                    B           G               A
top                 ↑           ↑               ↑
                    ║@{n}       ║@g             ║@{o}
otop    [───────────║───────────║──── {o} ──────•───────]
ringtop   [─────────•──── {n} ──║───────────────║───]
row       [                     •━━━ g.g↑       ║   ]  # M1
          [           {n}.sd↓                   ║   ]
                        {o}.sd↓ •━━━━━━━━━━━━━━━•
bottom    [──────────────── {n} ───────────────────]
obot    [──────────────────── {o} ──────────────────────]
"""


@dataclass(frozen=True)
class Case:
    """A block, its bulk net, whether its row is butted, and its picture,
    RING, SIDE or, around a second ring on `outer`, DOUBLE; and the PDKs
    that draw it, every one where empty."""

    block: Callable[[pdk_lib.Pdk], Block]
    bulk: str
    butted: bool = False
    side: bool = False
    outer: str = ""
    pdks: tuple[str, ...] = ()

    @property
    def picture(self) -> str:
        if self.outer:
            return DOUBLE.format(n=self.bulk, o=self.outer)
        return (SIDE if self.side else RING).format(n=self.bulk)

    def place(self, layout: Layout) -> NativeRows:
        rows = ring(
            tap(self.bulk, name="ringtop"),
            row("M1", name="row", sd="down", butted=self.butted),
            tap(self.bulk, name="bottom"),
            name="guard",
        )
        if self.outer:
            rows = ring(
                tap(self.outer, name="otop"),
                *rows,
                tap(self.outer, name="obot"),
                name="second",
            )
        return layout.place_rows(*rows)

    def routing(self) -> Picture:
        return parse(self.picture)


CASES: dict[str, Case] = {
    "nmos": Case(nmos, "vss"),
    "pmos": Case(pmos, "vdd"),
    "nmos_butted": Case(nmos, "vss", butted=True),
    "pmos_butted": Case(pmos, "vdd", butted=True),
    "nmos_side": Case(nmos, "vss", side=True),
    "pmos_side": Case(pmos, "vdd", side=True),
    # A PDK that gives a second ring's figures requires one around a marked
    # row's ring (`LayoutRules.second_ring`), as DOUBLE's cases draw.
    "nmos_marked": Case(functools.partial(nmos, stated=True), "vss", pdks=("sky130A",)),
    "pmos_marked": Case(functools.partial(pmos, stated=True), "vdd", pdks=("sky130A",)),
    "nmos_double": Case(
        functools.partial(nmos, stated=True, double=True),
        "vss",
        outer="vdd",
        pdks=("gf180mcuD",),
    ),
    "pmos_double": Case(
        functools.partial(pmos, stated=True, double=True), "vdd", outer="vss"
    ),
}
