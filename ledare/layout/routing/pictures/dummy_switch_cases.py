"""A switch and its dummy switch (`DummySwitch`), on rows of the tests'
own, drawn from routing pictures (`CASES`):

- "switch": an NMOS switch M1 of two fingers 1 um wide, from a to y,
  clocked by clk, and its dummy switch MD1 on y, half as wide: half as
  many fingers, as wide as the switch's, as a schematic's word
  `dummy_switch_size` sizes it, its drain and source both on y, gated by
  clkb, clk's complement. The row
  `MD1 M1` puts the dummy at the switch's left end, the two sharing the
  diffusion on y between them, as fingers of one width do.
- "stepped": M1 of one finger 1 um wide, and MD1 half as wide, a finger
  0.5 um wide, which the row `MD1 ~ M1` makes share M1's region on y,
  stepped between their widths.

Each gate of the row has a feed to a column, outwards; the region on a
has a feed below the row to a's column, and the regions on y a track
below that, with a feed from its last contact to y's column; each of
those nets' pins is a column to the top edge, and vss, the bulk, is the
rail of the taps below the row, which is its pin.

The block is the tests' own, not a block's, as routing and its tests
don't depend on blocks.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from fractions import Fraction

from ledare import parameters_pb2, units
from ledare.layout.layout import Layout, NativeRows, row, tap
from ledare.layout.routing.pictures import Picture, parse
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.intents import DummySwitch
from ledare.schematic.schematic import Block, Netlist, clock, ground, inout

# The dummy switch's width, as a fraction of its switch's.
RATIO = Fraction(1, 2)


def switch(pdk: pdk_lib.Pdk, fingers: int = 2) -> Block:
    """M1, an NMOS of `fingers` fingers 1 um wide, of the least length,
    from a to y, gated by clk, and MD1, its dummy switch on y, RATIO as
    wide, gated by clkb, clk's complement: `fingers` / 2 fingers 1 um
    wide where `fingers` is even, else `fingers` fingers 0.5 um wide."""
    core = pdk.device_class("core")
    least = units.nm(core.min_length_nm)
    size = parameters_pb2.MosfetSize(
        w=units.nm(1000 * fingers), l=least, fingers=fingers
    )
    # The dummy's size, RATIO as wide as the switch, as a schematic's
    # `dummy_switch_size` gives it: half as many fingers, each as wide as
    # the switch's, where that is a whole number, so that the two share
    # their diffusion at one width; else as many, each half as wide.
    halved = fingers % 2 == 0
    dummy_size = parameters_pb2.MosfetSize(
        w=units.nm(500 * fingers),
        l=least,
        fingers=fingers // 2 if halved else fingers,
    )
    netlist = Netlist()
    netlist.add("M1", core.nmos_of(size), d="y", g="clk", s="a", b="vss")
    dummy = core.nmos_of(dummy_size)
    netlist.add("MD1", dummy, d="y", g="clkb", s="y", b="vss")
    netlist.add_intents(DummySwitch("MD1", switch="M1", node="y", ratio=RATIO))
    ports = [
        inout("a"),
        inout("y"),
        clock("clk", complement="clkb"),
        clock("clkb", complement="clk"),
        ground("vss"),
    ]
    return netlist.build("dummy_switch", ports)


def place(layout: Layout, names: str = "MD1 M1") -> NativeRows:
    """The row `names`, the dummy switch at its switch's left end, sharing
    y with it, above the taps of vss."""
    return layout.place_rows(
        row(names, name="row", sd="down"),
        tap("vss", name="vss"),
    )


# MD1's gate a feed left to clkb's column K, M1's right to clk's C; a's
# contact, between M1's fingers, a feed below the row to A, right of it;
# y's contacts, at MD1's outer end, between MD1 and M1 and at M1's right
# end, a track below that, from whose last contact a feed runs to Y; the
# rail of vss, its pin.
SWITCH = """
                    K                       C       A     Y
top                 ↑                       ↑       ↑     ↑
                    ║@clkb                  ║@clk   ║@a   ║@y
row       [         •━━• clkb.g↑  clk.g↑ •━━•   ]   ║     ║  # MD1 M1
          [                                     ]   ║     ║
                            a.sd↓ •━━━━━━━━━━━━━━━━━•     ║
              y.sd↓ ━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━•
vss       [───────────── @vss ──────────────────]
"""


# As SWITCH, but M1's one finger has a on its right end, right of the
# region on y that it shares with MD1, which is y's last contact.
STEPPED = """
                    K                       C       A     Y
top                 ↑                       ↑       ↑     ↑
                    ║@clkb                  ║@clk   ║@a   ║@y
row       [         •━━• clkb.g↑  clk.g↑ •━━•   ]   ║     ║  # MD1 ~ M1
          [                                     ]   ║     ║
                                      a.sd↓ •━━━━━━━•     ║
              y.sd↓ ━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━•
vss       [───────────── @vss ──────────────────]
"""


@dataclass(frozen=True)
class Case:
    """A block of a switch and its dummy switch, the row that places them,
    and its picture."""

    block: Callable[[pdk_lib.Pdk], Block]
    names: str
    picture: str

    def place(self, layout: Layout) -> NativeRows:
        return place(layout, self.names)

    def routing(self) -> Picture:
        return parse(self.picture)


CASES: dict[str, Case] = {
    "switch": Case(lambda pdk: switch(pdk, fingers=2), "MD1 M1", SWITCH),
    "stepped": Case(lambda pdk: switch(pdk, fingers=1), "MD1 ~ M1", STEPPED),
}
