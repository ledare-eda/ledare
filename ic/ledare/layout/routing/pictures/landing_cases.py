"""Columns that land on a tap row's rail where the row's contacts are
strapped to it, or on a collector's track between its contacts, drawn from
routing pictures (pictures.md, "Landings on a rail" and "Landings on a
track"):

- BETWEEN: the preamplifier's tail and bias row, `M5 M0 | M0 M5` at its
  sizes, its sources strapped down to vss's rail, and vss's pins landing
  on the rail between those straps, as the rows engine's did, rather than
  at the rail's ends on m2 feeds.
- OVER: a landing on a strap's foot: the lower row's source, accessed up,
  rises to a landing on the rail at its x, where the upper row's source,
  at the same x, is strapped down to the rail.
- NEAR: as OVER, the upper row's contacts on vss either side of the axis,
  so that each strap's foot stands within m1's spacing of the landing's
  pad without touching it: what an order against the straps kept apart.
- BEYOND: the BETWEEN row with vss's pins beyond its ends: the rail drawn
  beyond the tap row's brackets takes the rail's m1 on to their landings
  there, and on to the cell's edges.
- TRACK: the BETWEEN row's six drains on one track, and two columns
  landing on it (◆) from the sources of a row above, where those stand:
  between the track's third and fourth contacts on sky130A, and over the
  vias of those contacts in part on gf180mcuD.

The blocks are the rows' own, not the preamplifier, as routing and its
tests don't depend on blocks.
"""

from __future__ import annotations

from collections.abc import Callable, Sequence
from dataclasses import dataclass

from ic.ledare import units
from ic.ledare.layout.layout import Layout, NativeRows, row, tap
from ic.ledare.layout.routing.pictures import Picture, Symmetry, mirror_x, parse
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout


def tail(pdk: pdk_lib.Pdk) -> Block:
    """The preamplifier's tail, M0, which mirrors the bias that its diode,
    M5, takes, at the preamplifier's sizes on gf180mcuD: twelve fingers
    and two, 2 um wide and 1 um long."""
    core = pdk.device_class("core")
    m0 = core.nmos(w=units.um(24), l=units.um(1), fingers=12)
    m5 = core.nmos(w=units.um(4), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M0", m0, d="tail", g="ibias", s="vss", b="vss")
    netlist.add("M5", m5, d="ibias", g="ibias", s="vss", b="vss")
    return netlist.build("landing_tail", [inout("tail"), inout("ibias"), ground("vss")])


def two_diodes(pdk: pdk_lib.Pdk) -> Block:
    """Two diode-connected transistors of two fingers each, whose sources
    share the axis."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    netlist.add("M0", device, d="x", g="x", s="vss", b="vss")
    netlist.add("M1", device, d="y", g="y", s="vss", b="vss")
    return netlist.build("landing_over", [inout("x"), inout("y"), ground("vss")])


def near(pdk: pdk_lib.Pdk) -> Block:
    """A transistor of one finger whose source and drain are both on vss,
    either side of the axis, above the lower diode of two_diodes: as long
    as the PDK's least on gf180mcuD and twice that on sky130A, so that on
    both, each strap's foot stands within m1's spacing of the landing on
    the axis without touching it."""
    core = pdk.device_class("core")
    length = core.min_length_nm * (2 if pdk.name == "sky130A" else 1)
    upper = core.nmos(w=units.um(1), l=length)
    lower = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    netlist.add("M0", upper, d="vss", g="x", s="vss", b="vss")
    netlist.add("M1", lower, d="y", g="y", s="vss", b="vss")
    return netlist.build("landing_near", [inout("x"), inout("y"), ground("vss")])


def track(pdk: pdk_lib.Pdk) -> Block:
    """The tail of ``tail``, its drains on ``tail`` as there, and above it a
    diode-connected transistor of four fingers whose sources are on
    ``tail``: three, the outer two of which the TRACK picture lands on the
    tail's track."""
    core = pdk.device_class("core")
    m0 = core.nmos(w=units.um(24), l=units.um(1), fingers=12)
    m5 = core.nmos(w=units.um(4), l=units.um(1), fingers=2)
    m1 = core.nmos(w=units.um(4), l=core.min_length_nm, fingers=4)
    netlist = Netlist()
    netlist.add("M0", m0, d="tail", g="ibias", s="vss", b="vss")
    netlist.add("M5", m5, d="ibias", g="ibias", s="vss", b="vss")
    netlist.add("M1", m1, d="x", g="x", s="tail", b="vss")
    return netlist.build("landing_track", [inout("x"), inout("ibias"), ground("vss")])


def _tail_rows(layout: Layout) -> NativeRows:
    return layout.place_rows(
        row("M5 M0 | M0 M5", name="tail", sd="down"), tap("vss", name="vss")
    )


def _track_rows(layout: Layout) -> NativeRows:
    # Room for a track between the rows and below the tail: 0.6 um, more
    # than the least that the picture draws in with single cuts; with two
    # by default, some vias keep one cut at these gaps on sky130A, where
    # the gaps that the lowering derives are wider (room_test.py).
    return layout.place_rows(
        row("M1 | M1", name="upper", sd="down"),
        row("M5 M0 | M0 M5", name="tail", sd="down"),
        tap("vss", name="vss"),
        gaps=[600, 600],
    )


def _over_rows(layout: Layout) -> NativeRows:
    # Room below the rail for the lower row's access's via.
    return layout.place_rows(
        row("M0 | M0", name="upper", sd="down"),
        tap("vss", name="vss"),
        row("M1 | M1", name="lower", sd="up"),
        gaps=[0, 800],
    )


def _near_rows(layout: Layout) -> NativeRows:
    return layout.place_rows(
        row("M0", name="upper", sd="down"),
        tap("vss", name="vss"),
        row("M1 | M1", name="lower", sd="up"),
        gaps=[0, 800],
    )


# The tail's six drains on one track below the row, whose end contacts
# step out to its pins, A and B; vss's pins, V and W, cross the track and
# land on the rail between the sources' straps.
BETWEEN = """
            A               V                             W               B
top         ↑               ↑                             ↑               ↑
            ║@tail          ║@vss                     @vss║          @tail║
tail    [   ║               ║    ibias.sd+g @ibias        ║               ║   ]  # M5 M0 | M0 M5
        [   •━• tail.sd↓ ━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━ tail.sd↓ •━•   ]
        [ vss.sd↓           ║                             ║                   ]
vss     [───────────────────•──────────── vss ────────────•───────────────────]
"""

# The lower row's source, on the axis, accessed up to a via below the rail,
# lands on the rail where the upper row's source, on the axis too, is
# strapped down to it.
OVER = """
                       T
upper   [ x.sd+g @x               ]  # M0 | M0
        [ vss.sd↓                 ]
vss     [────── @vss ──•──────────]
                       ┃
                       • vss.sd↑
lower   [ y.sd+g @y               ]  # M1 | M1
"""

# The lower row's source, on the axis, lands on the rail between the upper
# row's source and drain, both on vss and strapped down to it, each a
# little less than m1's spacing beyond the landing's pad.
NEAR = """
                       T
top                    ↑
                       ║@x
                  x.g↑ •
upper   [ vss.sd↓                 ]  # M0
vss     [────── @vss ──•──────────]
                       ┃
                       • vss.sd↑
lower   [ y.sd+g @y               ]  # M1 | M1
"""

# vss's pins beyond the row's ends, on the rail taken on beyond the tap
# row's brackets to their landings and on to the cell's edges, where the
# rail is vss's pin too; the tail's pin rises from its track's middle.
BEYOND = """
           V                            T                            W
top        ↑                            ↑                            ↑
           ║@vss                        ║@tail                   @vss║
tail       ║    [                       ║                       ]    ║  # M5 M0 | M0 M5
           ║    [ ibias.sd+g @ibias     ║                       ]    ║
           ║    [ tail.sd↓ ━━━━━━━━━━━━━•━━━━━━━━━━━━━ tail.sd↓ ]    ║
           ║    [ vss.sd↓                                       ]    ║
vss     ←──•────[──────────────────── @vss ─────────────────────]────•──→
"""

# The upper row's sources on a track below it, whose end contacts feed
# the tail's columns, L and R, which cross the tail row and land on the
# tail's track (◆) where they stand, between its contacts: one collector
# of the six drains, which the columns land on without taking a contact.
TRACK = """
                L                                    R
upper   [ x.sd+g @x                                           ]  # M1 | M1
                •━• tail.sd↓ ━━━━━━━━━━━━ tail.sd↓ •━•
tail    [       ║ ibias.sd+g @ibias  vss.sd↓         ║        ]  # M5 M0 | M0 M5
       tail.sd↓━◆━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━◆━tail.sd↓
vss     [──────────────── @vss ───────────────────────────────]
"""

# The rows are their own mirror images about the gate on the axis.
_AXIS = ("tail.ibias.g", "tail.ibias.g")


@dataclass(frozen=True)
class Case:
    """A block, its rows, its picture and its symmetry declarations."""

    block: Callable[[pdk_lib.Pdk], Block]
    place: Callable[[Layout], NativeRows]
    text: str
    symmetry: Sequence[Symmetry]

    def routing(self) -> Picture:
        return parse(self.text)


CASES: dict[str, Case] = {
    "between": Case(tail, _tail_rows, BETWEEN, (mirror_x(A="B", V="W", about=_AXIS),)),
    "over": Case(two_diodes, _over_rows, OVER, ()),
    "near": Case(near, _near_rows, NEAR, ()),
    "beyond": Case(tail, _tail_rows, BEYOND, (mirror_x(V="W", about=_AXIS),)),
    "track": Case(track, _track_rows, TRACK, (mirror_x(L="R", about=_AXIS),)),
}
