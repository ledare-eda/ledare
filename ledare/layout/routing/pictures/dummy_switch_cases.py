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

The block and its row are ledare/layout/switch_case.py's, the tests' own,
not a block's, as routing and its tests don't depend on blocks.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass

from ledare.layout.layout import Layout, NativeRows
from ledare.layout.routing.pictures import Picture, parse
from ledare.layout.switch_case import place, switch
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block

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
