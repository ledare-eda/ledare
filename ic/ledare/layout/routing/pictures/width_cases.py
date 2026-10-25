"""Wires of a stated width, drawn from routing pictures (pictures.md,
"Techniques", ``width``), on rows of the tests' own: an NMOS switch of
32 fingers, its gate's via above it, its drains (out) on a track below it,
between the row and the rail of its taps (vss), whose sources strap down
to the rail, each net's pin a column to the top edge: vss's left of the
gate's, out's right of it.

- ARRAYS: out's and vss's wires 2.4 um wide, and the rail as tall: the
  columns meet the track and the rail through arrays of cuts, 4 x 4 or
  more, which on gf180mcuD keep the larger space of its large arrays
  (V*.2b).
- WIDE: as ARRAYS, but the wires just wider than the PDK's wide metal
  (3.005 um on sky130A, 10.005 um on gf180mcuD), which keeps more space
  from the layer's other shapes: the gate's column stands between out's
  and vss's at that space.

The blocks are the tests' own, not a block's, as routing and its tests
don't depend on blocks.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass

from ic.ledare import units
from ic.ledare.layout.layout import Layout, NativeRows, row, tap
from ic.ledare.layout.routing.pictures import Picture, Stated, parse, width
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout


def switch(pdk: pdk_lib.Pdk) -> Block:
    """An NMOS of 32 fingers, 2 um wide, from out to vss, gated by g."""
    core = pdk.device_class("core")
    m0 = core.nmos(w=units.um(64), l=core.min_length_nm, fingers=32)
    netlist = Netlist()
    netlist.add("M0", m0, d="out", g="g", s="vss", b="vss")
    return netlist.build("width_switch", [inout("out"), inout("g"), ground("vss")])


# The gate's via above the row, its drains' track below, and the sources
# strapped down across that channel to the rail, which vss's column lands
# on; out's column rises from its track's last contact.
ROUTING = """
                    V           G               O
top                 ↑           ↑               ↑
                    ║@vss       ║@g             ║@out
switch    [         ║           •━━━ g.g↑       ║   ]  # M0
          [         ║ vss.sd↓                   ║   ]
                    ║   out.sd↓ ━━━━━━━━━━━━━━━━•
vss       [─────────•──── vss ──────────────────────]
"""


@dataclass(frozen=True)
class Case:
    """The wires' and the rail's width on a PDK, which the rows' gap holds."""

    wide: Callable[[Tech], int]

    def place(self, layout: Layout) -> NativeRows:
        wide = self.wide(layout.tech)
        return layout.place_rows(
            row("M0", name="switch", sd="down"),
            tap("vss", name="vss"),
            # The drains' track and, beside the rail, the landing's pads,
            # a wide wire's spacing apart.
            gaps=[wide + 1000],
            rail_widths={"vss": wide},
        )

    def routing(self) -> Picture:
        return parse(ROUTING)

    def techniques(self, tech: Tech) -> tuple[Stated, ...]:
        return (width(("out", "vss"), self.wide(tech)),)


def _wide_metal(tech: Tech) -> int:
    """A little wider than the PDK's wide metal on m2 and m3, on the grid."""
    least = max(tech.layer(layer).wide_width_nm for layer in ("m2", "m3"))
    return -(-(least + 100) // (2 * tech.grid)) * 2 * tech.grid


CASES: dict[str, Case] = {
    "arrays": Case(lambda tech: 2400),
    "wide": Case(_wide_metal),
}
