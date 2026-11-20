"""The low-offset OTA's layout: its rows, placed natively
(`place_ota_low_offset`), routed from a picture, ROUTING, with two of the
inputs' columns and an m2 strip of vss over the substrate tap's rail drawn
over it, COLUMNS.

The rows, top to bottom: the supply's tap; the load as a cross-coupled
quad, `M3 M4 | M3 M4` over `M4 M3 | M4 M3`, the upper row's sources and
drains escaping up and the lower row's down, a well tap between them
(`vdd_load`); a second well tap and a substrate tap; the input pair as a
quad, `M1 M2 | M1 M2` over `M2 M1 | M2 M1`, both rows' sources and drains
escaping down, as facing rows can't take x's and out's drains on one track
each, a substrate tap between them, below the upper row's tracks
(`vss_pair`); the tail and the bias transistor, `M5 M6 | M6 M5`, the bias
transistor's halves sharing their drain on the axis; and the ground's tap.
Each transistor of a quad has a quarter of its fingers in each of four
places, whose centroid is the middle of the quad, and the right half of
each row is the left one's mirror image.

The tap rows keep every point of every row's diffusion within the PDK's
latch-up distance of a tap. sky130A holds its blocks to 6 um, SkyWater's
distance where the chip doesn't mark them low tap density
(docs/proposals/done/signoff.md, decision 4), which rows as tall as
the quads', 6 um and more, meet only between two tap rows, so each quad
has one between its rows; gf180mcuD's 20 um doesn't need them, but one
picture draws both PDKs' rows.

x and out, the pair's and the load's drains, have drains on both sides of
the axis in every row of the quads, so each row's are collected on one
track across the axis, x's and out's on two lines of each channel. A
column each, X and O, either side of the axis, lands (◆) on its net's four
tracks; out's is its pin between the load and the pair. They stand next
to the axis, where on gf180mcuD the load's tracks of x and out reach past
it by only 0.33 um. The load's diode, M3, has its drains strapped to its
row's gates (`x.sd+g`) in each of the load's rows, as `vdd_load` stands
between their gates: the gates' contacts are at +-6.85 um on gf180mcuD
and one on the axis on sky130A, so no one order of the picture's could
land X on them.

The inputs cross the axis on four m2 tracks above the pair, i3 to i0, as
the preamplifier's do (decisions/authored_routing.md, "Nets that cross the
axis cross on four m2 tracks"): each side has a column for each input, standing on
the upper row's gate, E (inp) and G (inn) on the left, and each falls
through that row to a feed below it, which reaches the lower row's gate of
its input on its side, under the other column: E's to inp's under G, G's
to inn's under E. G and P stand over those gates' accesses, so COLUMNS
draws them over ROUTING (pictures.md, "A run over what it doesn't join").
The crossing's middle tracks and steps aren't mirror images, so next to
the substrate tap's rail, with the well beyond it, the inputs coupled to
vdd unalike, 0.43 against 0.49 fF on sky130A, which the symmetry test
fails; an m2 strip of vss over that rail, from S's landing to R's, in
COLUMNS, stands between, and they couple to vdd alike.

The tail: each of the pair's rows' sources is collected below it, and K
and Q join the two tracks beside the quads' ends; the bias's drains,
collected below its row, rise on the axis, T, to the lower row's middle
source. vdd's columns, V and W, join the well taps' rails at the load's
ends, and vss's, S and R, the substrate taps' rails, between the tail's
columns and the inputs'.

Every port's pin is a piece of the routing, as the base OTA's are
(decisions/blocks.md, "The OTA's pins are where its picture exports them,
for now"): out's on O, the inputs' on E and U beside the pair's upper
row, inp's left of the axis and inn's right of it, as in the base OTA,
ibias's on its m1 strap, and the supplies' on their rails, vdd's the top
one and vss's the bottom one, each its own mirror image about the axis:
on the load's first strap, M3's, vdd's pin took M3's sources closer
together on vdd than M4's, past what the symmetry test allows, and they
are equal without it; vss's, on the bias's first strap, stood on one
side too. The symmetry holds for that interface, each rail one ideal
connection, not for a supply joined at one point of a rail. No
pin crosses the quads, so nothing but their own nets' metal is over them
(`TECHNIQUES`).
"""

from __future__ import annotations

from collections.abc import Sequence

from blocks.ota.ota import ota
from blocks.ota.ota_pb2 import OtaParameters
from ledare.layout.layout import (
    Gap,
    Layout,
    NativeRows,
    TwoCuts,
    layout,
    ring,
    row,
    tap,
    two_cuts,
)
from ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    Stated,
    clear,
    draw,
    expand,
    half_turn,
    least_spaces,
    mirror_x,
    no_end_pads,
    overlay,
    parse,
)

ROUTING = """
            V             K   S           E           G                 X           T           O                 P           U           R   Q             W
vdd       [─•──────────────────────────────────────────────────────────────────── @vdd ─────────────────────────────────────────────────────────────────────•─]
out_top     ║                                                 out.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━◆━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ out.sd↑      ║
x_top       ║     x.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━◆━━━━━━━━━━━━━━━━━━━━━━━║━ x.sd↑                                                    ║
load1     [ ║   vdd.sd↑                                                 ║                       ║                                                           ║ ]  # M3 M4 | M3 M4
          [ ║                   x.sd+g                                  ║                       ║                                                           ║ ]
vdd_load  [─•───────────────────────────────────────────────────────────║───────── vdd ─────────║───────────────────────────────────────────────────────────•─]
load2     [ ║   vdd.sd↓                                                 ║                       ║                                                           ║ ]  # M4 M3 | M4 M3
          [ ║                   x.sd+g                                  ║                       ║                                                           ║ ]
out_low     ║     out.sd↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━◆━out.sd↓                                                   ║
x_low       ║                                                   x.sd↓ ━━◆━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ x.sd↓        ║
vdd2      [─•───────────────────────────────────────────────────────────║───────── vdd ─────────║───────────────────────────────────────────────────────────•─]
vss2      [───────────────────•─────────────────────────────────────────║───────── vss ─────────║─────────────────────────────────────────•───────────────────]
i3                            ║                       •━━━━━━━━━━━━━━━━━║━━━━━━━━◦     ┏━━━━━━━━║━━━━━━━━━━━━━━━━━•                       ║
                              ║                       ║                 ║              ┃        ║                 ║                       ║
i2                            ║           •━━━━━━━━━━━║━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━┛  ◦━━━━━║━━━━━━━━━━━━━━━━━║━━━━━━━━━━━•           ║
                              ║           ║           ║                 ║                       ║                 ║           ║           ║
i1                            ║           •━━━━━━━━━━━║━━━━━━━━━━━━━━━━━║━━━━━◦  ┏━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━║━━━━━━━━━━━•           ║
                              ║           ║           ║                 ║        ┃              ║                 ║           ║           ║
i0                            ║           ║           •━━━━━━━━━━━━━━━━━║━━━━━━━━┛     ◦━━━━━━━━║━━━━━━━━━━━━━━━━━•           ║           ║
                              ║           ║           ║                 ║                       ║                 ║           ║           ║
in_gates                      ║    inp.g↑ •    inn.g↑ •                 ║                       ║                 • inp.g↑    • inn.g↑    ║
pair1         [               ║           ║@inp                         ║                       ║@out                     @inn║           ║               ]  # M1 M2 | M1 M2
x1                            ║    x.sd↓ ━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━◆━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━x.sd↓     ║           ║
out1                          ║           ║  out.sd↓ ━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━◆━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━out.sd↓   ║
tail1           tail.sd↓━━◆━━━║━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━║━━━◆━tail.sd↓
vss_pair  [───────────────║───•───────────║─────────────────────────────║───────── vss ─────────║─────────────────────────────║───────────•───║───────────────]
feed1                     ║   ║           •━━━━━━━━━━━• inp.g↑          ║                       ║          inn.g↑ •━━━━━━━━━━━•           ║   ║
                          ║   ║                                         ║                       ║                                         ║   ║
feed2                     ║   ║    inn.g↑ •━━━━━━━━━━━•                 ║                       ║                 •━━━━━━━━━━━• inp.g↑    ║   ║
pair2         [           ║   ║                                         ║                       ║                                         ║   ║           ]  # M2 M1 | M2 M1
out2                      ║   ║  out.sd↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━◆━━━━━out.sd↓                             ║   ║
x2                        ║   ║                                 x.sd↓ ━━◆━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━x.sd↓   ║   ║
tail2           tail.sd↓━━◆━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━◆━tail.sd↓
bias                          ║                           [     ibias.sd+g @ibias   ║                         ]                           ║  # M5 M6 | M6 M5
                              ║                           [     tail.sd↓ ━━━━━━━━━━━•━━━━━━━━━━━ tail.sd↓     ]                           ║
                              ║                           [     vss.sd↓                                       ]                           ║
vss       [───────────────────•────────────────────────────────────────────────── @vss ───────────────────────────────────────────────────•───────────────────]
"""

# vss's m2 strip over the substrate tap's rail, from S's landing to R's,
# between the inputs' crossing and the well (see the module's docstring);
# and G's and P's columns from the upper row's gates' accesses down to the
# lower row's, across `vss_pair`, over the lower row's gates' accesses on
# their x, which the feeds from E and U end at. A via at each end stacks
# on ROUTING's.
COLUMNS = """
                              S           E           G                 X           T           O                 P           U           R
vss2                          •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•
in_gates                                              •                                                           •
                                                      ║                                                           ║
                                                      ║                                                           ║
                                                      ║                                                           ║
                                                      ║                                                           ║
                                                      ║                                                           ║
                                                      ║                                                           ║
                                                      ║                                                           ║
                                                      •                                                           •
"""

SYMMETRY = (
    mirror_x(x="out", inp="inn", V="W", K="Q", S="R", E="U", G="P", X="O"),
    half_turn(x="out", center="T", within=("out_top", "x_top")),
    half_turn(x="out", center="T", within=("out_low", "x_low")),
    half_turn(inn="inp", center="T", within=("i3", "i0")),
    half_turn(x="out", center="T", within=("x1", "out1")),
    half_turn(x="out", center="T", within=("out2", "x2")),
)

# Both quads' rows kept clear of other nets' metal, with the tap row between
# each quad's rows, which finish checks in the drawn cell.
TECHNIQUES = (
    clear("load1", "vdd_load", "load2"),
    clear("pair1", "vss_pair", "pair2"),
)

# On gf180mcuD x's and out's m3 columns either side of the axis keep the
# least space between them: at G13's relaxed space each stands 15 nm
# further out over M1's and M2's gates, 1.09 % of each gate's area, past
# the 1 % that the pair's no unrelated conductors allows.
_LEAST_SPACES = {
    "gf180mcuD": (
        least_spaces(
            ("x", "out"),
            layers="m3",
            why=(
                "x's and out's m3 columns either side of the axis at the "
                "relaxed space would cover 1.09 % of M1's and M2's gates, "
                "past the 1 % that the pair's no unrelated conductors allows"
            ),
        ),
        # Their lines end at the landings that they rise to, where the room
        # of DMF.5's end pads, which the lowering would keep
        # (decisions/authored_routing.md, "The lowering keeps the room of
        # the end pad ..."), would stand each further out over the gates.
        no_end_pads(
            ("x", "out"),
            layers="m3",
            at=(
                "landing.O.out2",
                "landing.O.out_top",
                "landing.X.x2",
                "landing.X.x_top",
            ),
            why=(
                "x's and out's m3 columns stand at the least space between "
                "M1's and M2's gates, with no room for their end pads"
            ),
        ),
        # The ends of the tail's, out's and x's collectors over the upper
        # pair row, stacked in its channel to vss_pair: the rooms of their
        # end pads (decisions/authored_routing.md, "The lowering keeps the
        # room of the end pad ...") stood the pair's two rows 5.17 um apart,
        # past the 5 um that the pair's matching asks for compactness, and
        # every one of the six is needed for the rows to fit: matching wins
        # over the pad guideline in this OTA (the user's decision,
        # 2026-11-19).
        no_end_pads(
            ("tail", "out", "x"),
            layers="m2",
            at=(
                "pair1.tail.sd.collect.via0",
                "pair1.tail.sd.collect.via4",
                "pair1.out.sd.collect.via0",
                "pair1.out.sd.collect.via1",
                "pair1.x.sd.collect.via0",
                "pair1.x.sd.collect.via1",
            ),
            why=(
                "the ends of the collectors stacked over the upper pair row, "
                "whose end pads' rooms stand the pair's rows past the 5 um "
                "that its matching allows; matching wins in a low-offset OTA"
            ),
        ),
    )
}


# The rows of contacts of the tap rows beyond the quads, vdd and vdd2 in
# the well and vss2 and vss in the substrate, by PDK, else one: on sky130A
# two, as one row in every tap held 2.16 % of the well's channels' area
# and 2.22 % of the substrate's, short of Ledare's rough estimate of more
# than 3 % (GF180MCU's LU.7), where two hold 3.60 % and 3.70 %, the cell
# 0.16 um taller; the quads' own tap rows, between their rows, keep one
# (README.md, "ota_low_offset", "Layout").
_OUTER_CONTACT_ROWS = {"sky130A": 2}

# Whether a guard ring surrounds each quad, by PDK, as the layout wanted
# (README.md, "ota_low_offset"): on sky130A, the cell 1.8 % larger, every
# check and the spec after layout passing; not on gf180mcuD, where the
# rings, the cell 6.9 % larger, put the picture's vdd landings at the
# load's ends on the rings' corners, single cuts there, and left the load's
# diode and the bias a via short of its matched enclosure, which the
# picture would need redrawn for (G6 of proposals/done/pdk_rules.md).
_RINGED = {"sky130A": True}


def place_ota_low_offset(layout: Layout, gaps: Sequence[Gap] = ()) -> NativeRows:
    """Place the rows that ROUTING routes, `gaps` apart: normally none
    given, which means `auto`, as near as the rules let them until the
    lowering places them again where the routing needs room."""
    outer = _OUTER_CONTACT_ROWS.get(layout.pdk.name, 1)
    load = (
        tap("vdd", name="vdd", contact_rows=outer),
        row("M3 M4 | M3 M4", name="load1", sd="up"),
        tap("vdd", name="vdd_load"),
        row("M4 M3 | M4 M3", name="load2", sd="down"),
        tap("vdd", name="vdd2", contact_rows=outer),
    )
    pair = (
        tap("vss", name="vss2", contact_rows=outer),
        row("M1 M2 | M1 M2", name="pair1", sd="down"),
        tap("vss", name="vss_pair"),
        row("M2 M1 | M2 M1", name="pair2", sd="down"),
        row("M5 M6 | M6 M5", name="bias", sd="down"),
        tap("vss", name="vss", contact_rows=outer),
    )
    if _RINGED.get(layout.pdk.name, False):
        # The well's taps around the load's quad and the substrate's around
        # the pair's, with the bias below it, the outer tap rows joined at
        # their ends.
        load = ring(*load, name="load_ring")
        pair = ring(*pair, name="pair_ring")
    return layout.place_rows(*load, *pair, gaps=gaps)


def routing() -> Picture:
    """ROUTING with COLUMNS over it, as draw_ota_low_offset expands it."""
    return overlay(parse(ROUTING), parse(COLUMNS))


def techniques(pdk: str) -> tuple[Stated, ...]:
    """The techniques that the picture draws on the PDK named ``pdk``: the
    quads clear (`TECHNIQUES`), and on gf180mcuD x's and out's m3 columns at
    the least space, without their end pads, and the ends of the collectors
    over the upper pair row without theirs (`_LEAST_SPACES`)."""
    return (*TECHNIQUES, *_LEAST_SPACES.get(pdk, ()))


# On gf180mcuD the lower pair row's gate accesses take their two cuts along
# x, across their lines: along them, as the pads' line ends would have them,
# they part the pair's rows to 5.3 um, past the 5 um that the quad's
# compactness allows (README.md, "Matching").
_TWO_CUTS = {
    "gf180mcuD": two_cuts(
        (
            "pair2.inn.gate.access.2.via",
            "pair2.inn.gate.access.via",
            "pair2.inp.gate.access.2.via",
            "pair2.inp.gate.access.via",
        ),
        along="x",
    )
}


def cut_statements(pdk: str) -> tuple[TwoCuts, ...]:
    """The rooms that the layout states on the PDK named ``pdk``: on
    gf180mcuD the lower pair row's gate accesses' two cuts along x
    (`_TWO_CUTS`)."""
    return (_TWO_CUTS[pdk],) if pdk in _TWO_CUTS else ()


def draw_ota_low_offset(layout: Layout) -> Drawn:
    """Place the rows (`place_ota_low_offset`) and route them from the
    picture, with the rooms that the layout states (`cut_statements`)."""
    stated = cut_statements(layout.pdk.name)
    if stated:
        layout.state(*stated)
    native = place_ota_low_offset(layout)
    expansion = expand(
        routing(),
        native,
        name="ota_low_offset",
        symmetry=SYMMETRY,
        techniques=techniques(layout.pdk.name),
    )
    return draw(layout, expansion, native)


@layout(schematic=ota)
def ota_low_offset_layout(p: OtaParameters, layout: Layout) -> None:
    """The input pair and the load as cross-coupled quads, in mirror image
    about a vertical axis, the tail and the bias transistor below them,
    routed from the picture."""
    draw_ota_low_offset(layout)
