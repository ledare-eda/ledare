"""Rows with dummies at their ends (`row(..., dummies=n)`), drawn from
routing pictures, on rows of the tests' own, each row's ends on its bulk,
so that its dummies are tied where they are, nothing routed to them:

- TWO: an NMOS of two fingers, its sources at both ends of the row, with
  two dummies at each end.
- ONE_FINGER: two NMOS of one finger each, of the least length, sharing
  their drain, their sources at the row's ends, with a dummy at each end:
  on sky130A the dummy stands 390 nm from its end finger, whose head
  reaches 90 nm past its gate, against the row's 280 nm.
- BUTTED: TWO's NMOS without dummies, a tap of p+ butted against each of
  its sources at the row's ends (`row(..., butted=True)`), which LVS
  takes for the substrate's, as the tap row's.

Each row's gates have a via above the row and a column to the top edge,
its drain's contact a feed below it, between the row and the rail of its
taps (vss), whose sources strap down to the rail, and each net's pin a
column to the top edge.

The blocks are the tests' own, not a block's, as routing and its tests
don't depend on blocks.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass

from ic.ledare import units
from ic.ledare.layout.layout import Layout, NativeRows, row, tap
from ic.ledare.layout.routing.pictures import Picture, parse
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout


def two(pdk: pdk_lib.Pdk) -> Block:
    """An NMOS of two fingers 1 um wide, from a to vss, gated by g."""
    core = pdk.device_class("core")
    m1 = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    netlist.add("M1", m1, d="a", g="g", s="vss", b="vss")
    return netlist.build("dummies_two", [inout("a"), inout("g"), ground("vss")])


def one_finger(pdk: pdk_lib.Pdk) -> Block:
    """Two NMOS of one finger 1 um wide, of the least length, from y to
    vss, gated by b and c."""
    core = pdk.device_class("core")
    m = core.nmos(w=units.um(1), l=core.min_length_nm)
    netlist = Netlist()
    netlist.add("M2", m, d="y", g="b", s="vss", b="vss")
    netlist.add("M3", m, d="y", g="c", s="vss", b="vss")
    ports = [inout("y"), inout("b"), inout("c"), ground("vss")]
    return netlist.build("dummies_one_finger", ports)


# M1's gates' via above the row, at its gates' middle, and its drain's
# contact below it, which a feed takes right to a's column; the sources
# strapped down across that channel to the rail, which vss's column lands
# on.
TWO = """
                    V           G               A
top                 ↑           ↑               ↑
                    ║@vss       ║@g             ║@a
row       [         ║           •━━━ g.g↑       ║   ]  # M1
          [         ║ vss.sd↓                   ║   ]
                    ║     a.sd↓ •━━━━━━━━━━━━━━━•
vss       [─────────•──── vss ─────────────────────]
"""

# As TWO, but M2's and M3's gates each with a feed to its column, outwards,
# as their contacts are nearer than two columns can be, and their shared
# drain's contact between them.
ONE_FINGER = """
                    V      B                  C     Y
top                 ↑      ↑                  ↑     ↑
                    ║@vss  ║@b                ║@c   ║@y
row       [         ║      •━━• b.g↑  c.g↑ •━━•     ║   ]  # M2 M3
          [         ║ vss.sd↓                       ║   ]
                    ║          y.sd↓ •━━━━━━━━━━━━━━•
vss       [─────────•──── vss ─────────────────────────]
"""


@dataclass(frozen=True)
class Case:
    """A block, its row of transistors, the dummies at the row's ends and
    whether taps butt them, and its picture."""

    block: Callable[[pdk_lib.Pdk], Block]
    names: str
    dummies: int
    picture: str
    butted: bool = False

    def place(self, layout: Layout) -> NativeRows:
        return layout.place_rows(
            row(
                self.names,
                name="row",
                sd="down",
                dummies=self.dummies,
                butted=self.butted,
            ),
            tap("vss", name="vss"),
        )

    def routing(self) -> Picture:
        return parse(self.picture)


CASES: dict[str, Case] = {
    "two": Case(two, "M1", 2, TWO),
    "one_finger": Case(one_finger, "M2 M3", 1, ONE_FINGER),
    "butted": Case(two, "M1", 0, TWO, butted=True),
}
