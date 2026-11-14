"""Wires of a stated width, drawn from routing pictures (pictures.md,
"Techniques", ``width``), on rows of the tests' own: an NMOS switch of
32 fingers (but SQUARE_SMALL's), its gate's via above it, its drains
(out) on a track below it, between the row and the rail of its taps
(vss), whose sources strap down to the rail, each net's pin a column to
the top edge: vss's left of the gate's, out's right of it.

- ARRAYS: out's and vss's wires 2.4 um wide, and the rail as tall: the
  columns meet the track and the rail through arrays of cuts, 4 x 4 or
  more, which on gf180mcuD keep the larger space of its large arrays
  (V*.2b).
- WIDE: as ARRAYS, but the wires just wider than the PDK's wide metal
  (3.005 um on sky130A, 10.005 um on gf180mcuD), which keeps more space
  from the layer's other shapes: the gate's column stands between out's
  and vss's at that space.
- LAYERS: as ARRAYS, but the width on m3 alone (``layers="m3"``): the
  columns 2.4 um wide, out's track on m2 at its least, and the via where
  out's column meets it two cuts, as the lowering draws any via; vss's
  column lands on the rail through two cuts at each level too, as its only
  m2, the landing's pad, is on a layer that the width leaves out, which
  stays two cuts'.
- STACKED: out's and vss's columns on m4 (STACKED_ROUTING), the width on
  m4 alone: every via that they meet two cuts, and its pads on m2 and
  m3, which the width leaves out, two cuts', though only the vias' pads
  are there.
- PADS: as ARRAYS, but the width on m2 and m3 (``layers=("m2", "m3")``),
  where vss's only m2 is its landing's pad: the same cell as ARRAYS', the
  pad sized as the arrays between the rail and the wide column hold.
- STACKED_PADS: STACKED_ROUTING, out's width on m2 and m3: out's track
  wide and its via's pad on m3 an array's below two cuts to its column on
  m4, which keeps its least: a column on a metal that the width leaves
  out kept narrow above its net's sized wire. vss, whose only m2 and m3
  there are its landing's pads, which no sized wire meets, isn't named:
  finish refuses a net that a width sizes no wire of.
- NEIGHBOURS: as ARRAYS, but the rail at its least and a second tap of
  vss below it (NEIGHBOURS_ROUTING), which vss's column lands on too: its
  landings' arrays of via2, which reach past the rails, a row apart,
  stand at least the array's space apart,
  so that the PDK's deck, which reads cuts near each other as one array,
  finds one at its space (V*.2b).
- SQUARE: as NEIGHBOURS, vss alone sized, as wide as holds 2 x 2 cuts of
  via2 at their space, and a second column of vss beside its first
  (SQUARE_ROUTING), both landing on both taps: four small arrays, which
  the deck reads as one of 4 x 4 cuts under its space, stand a pitch
  apart, so that it reads none.
- SQUARE_SMALL: SQUARE on a switch of 6 fingers: the same arrays and the
  same selection of the arrays' rule, in a request a quarter of the size,
  which the lowering's curated corpus holds (routing/lowering/corpus.py).

The blocks are the tests' own, not a block's, as routing and its tests
don't depend on blocks.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass

from ic.ledare import units
from ic.ledare.layout.devices import primitives
from ic.ledare.layout.layout import Layout, NativeRows, auto, row, tap
from ic.ledare.layout.routing.pictures import Picture, Stated, parse, width
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout


def switch(pdk: pdk_lib.Pdk, fingers: int = 32) -> Block:
    """An NMOS of ``fingers`` fingers, each 2 um wide, from out to vss,
    gated by g."""
    core = pdk.device_class("core")
    m0 = core.nmos(w=units.um(2 * fingers), l=core.min_length_nm, fingers=fingers)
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


# ROUTING with out's and vss's columns on m4: out's meets its track on m2
# through a via whose m3 is its pad alone, and vss's lands on the rail
# through pads on m2 and m3.
STACKED_ROUTING = """
                    V           G               O
top                 ↑           ↑               ↑
                    ┇@vss       ║@g             ┇@out
switch    [         ┇           •━━━ g.g↑       ┇   ]  # M0
          [         ┇ vss.sd↓                   ┇   ]
                    ┇   out.sd↓ ━━━━━━━━━━━━━━━━•
vss       [─────────•──── vss ──────────────────────]
"""


# ROUTING with a second tap of vss below the rail, which vss's column
# lands on too.
NEIGHBOURS_ROUTING = """
                    V           G               O
top                 ↑           ↑               ↑
                    ║@vss       ║@g             ║@out
switch    [         ║           •━━━ g.g↑       ║   ]  # M0
          [         ║ vss.sd↓                   ║   ]
                    ║   out.sd↓ ━━━━━━━━━━━━━━━━•
vss       [─────────•──── vss ──────────────────────]
                    ║
vss2      [─────────•──── vss ──────────────────────]
"""


# NEIGHBOURS_ROUTING with a second column of vss, W, beside V, landing
# on both taps.
SQUARE_ROUTING = """
                    V     W     G               O
top                 ↑           ↑               ↑
                    ║@vss       ║@g             ║@out
switch    [         ║           •━━━ g.g↑       ║   ]  # M0
          [         ║ vss.sd↓                   ║   ]
                    ║   out.sd↓ ━━━━━━━━━━━━━━━━•
vss       [─────────•─────•── vss ──────────────────]
                    ║     ║
vss2      [─────────•─────•── vss ──────────────────]
"""


@dataclass(frozen=True)
class Case:
    """The wires' and the rail's width on a PDK, which the rows' gap holds,
    the metals that the width sizes (every one from m2 up where it names
    none), the picture, and the nets that the width names."""

    wide: Callable[[Tech], int]
    layers: tuple[str, ...] = ()
    text: str = ROUTING
    nets: tuple[str, ...] = ("out", "vss")
    # The switch's fingers.
    fingers: int = 32

    def place(self, layout: Layout) -> NativeRows:
        wide = self.wide(layout.tech)
        # NEIGHBOURS' taps keep their least rails, which its landings'
        # arrays of via2 reach past, so that only the landings' pads hold
        # the taps apart.
        second = (
            (tap("vss", name="vss2"),)
            if self.text in (NEIGHBOURS_ROUTING, SQUARE_ROUTING)
            else ()
        )
        return layout.place_rows(
            row("M0", name="switch", sd="down"),
            tap("vss", name="vss", rail_width=None if second else wide),
            *second,
            # The drains' track and, beside the rail, the landing's pads,
            # a wide wire's spacing apart.
            gaps=[wide + 1000, *(auto for _ in second)],
        )

    def routing(self) -> Picture:
        return parse(self.text)

    def techniques(self, tech: Tech) -> tuple[Stated, ...]:
        return (width(self.nets, self.wide(tech), layers=self.layers or None),)


def _two_cuts(tech: Tech) -> int:
    """As wide as a via2's pads hold 2 x 2 cuts at their space, on the
    grid."""
    cut = tech.cut("via2")
    inset = primitives.array_inset(tech, "via2", ("m2", "m3"))
    least = 2 * cut.size_nm + cut.space_nm + 2 * inset
    return -(-least // (2 * tech.grid)) * 2 * tech.grid


def _wide_metal(tech: Tech) -> int:
    """A little wider than the PDK's wide metal on m2 and m3, on the grid."""
    least = max(tech.layer(layer).wide_width_nm for layer in ("m2", "m3"))
    return -(-(least + 100) // (2 * tech.grid)) * 2 * tech.grid


CASES: dict[str, Case] = {
    "arrays": Case(lambda tech: 2400),
    "wide": Case(_wide_metal),
    "layers": Case(lambda tech: 2400, layers=("m3",)),
    "stacked": Case(lambda tech: 2400, layers=("m4",), text=STACKED_ROUTING),
    "pads": Case(lambda tech: 2400, layers=("m2", "m3")),
    "stacked_pads": Case(
        lambda tech: 2400, layers=("m2", "m3"), text=STACKED_ROUTING, nets=("out",)
    ),
    "neighbours": Case(lambda tech: 2400, text=NEIGHBOURS_ROUTING),
    "square": Case(_two_cuts, text=SQUARE_ROUTING, nets=("vss",)),
    "square_small": Case(_two_cuts, text=SQUARE_ROUTING, nets=("vss",), fingers=6),
}
