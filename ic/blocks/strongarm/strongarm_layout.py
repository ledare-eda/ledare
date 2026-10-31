"""The StrongARM's layout: the plain pair's rows, routed from a picture
whose outputs cross on three levels (`strongarm_layout`), or, where the
parameters choose (`output_crossing: FOUR_TRACKS`, which the variant
strongarm_four_tracks sets), on four tracks (FOUR_TRACKS, below). Both
place the same rows (`place_strongarm`) and draw their pictures with the
tail's column (TAIL), the declarations (SYMMETRY) and the techniques
(TECHNIQUES), as `draw_from_picture` draws both.

The PMOS row's drains collect above it and its gates escape below it, as
the NMOS latch's gates escape above that row and its drains below it (drain), so
that both latches' gates meet in the channel between them. Each output's
drains join on a trunk on its own side (N, P), which rises to the top edge
as its pin; its gates on the other side join on a column (G, H) beside
them, and above the supply's tap the outputs cross from column to trunk.

The crossing is on three levels (the lines upper, mid and lower) between
two vdd tracks (above and below). G and H end on mid, from which outp
steps up to upper and outn down to lower, each to cross the axis to its
trunk: outn's route is outp's turned half a turn, so each output rises as
far and has the other output beside it on one side and vdd on the other.
The vdd tracks join two columns of vdd, which the picture draws at the
rail's ends, where a landing stands beyond the row's straps on that side:
they land just beyond the PMOS row's outermost straps, 2.84 um from the axis
on gf180mcuD and 2.15 um on sky130A, where the rail reaches 6.3 and 4.77
um. On two tracks, the upper output's longer route and the lower one's
nearness to the clock's metal below gave the outputs unequal capacitances,
which cancelled each other in the offset (README.md, "The picture's layout").

The internal nodes' columns (A, B) rise from the pair's outermost drains
to the reset switches' drains, and join the latch's sources on the way.
The tail rises from the tail transistor on the axis to the pair's sources;
the clock leaves the tail's gate on m2 (line clock) for two columns (C, D)
that rise over the pair to the channel above it (jog), and from there on
the axis to the PMOS row's gates and the top edge. The inputs leave their
gates' vias on m2, on the line below the clock's track, for columns of
their own beside the tail's (E and F), which fall over the tail row to
the bottom edge where the parameters state (`pins`): as near the axis as
the tail's column allows, so that a SAR ADC's DAC, whose two arrays' top
plates meet the inputs there, stands close below the cell (README.md,
"Standing on the DAC"). The jogs pass under the clock's track, for which
the lowering widens the channel between the pair and the tail
(place_strongarm). An arrow on the line top, or the last, ends each of
these columns, the outputs' trunks, the clock's and the inputs', at the
cell's edge, where the schematic says that a parent joins its port, so
that its pin reaches the edge.

A substrate tap row, vss2, stands between the latch and the pair, below
the clock's jog, as sky130A holds its blocks to 6 um, SkyWater's tap
distance where the chip doesn't mark them low tap density
(ic/ledare/docs/proposals/done/signoff.md, decision 4): with the ground's tap
alone, below the tail, the latch's furthest point was 7.85 um from it. A,
B, C and D cross vss2's rail, and two m2 columns of vss, beyond the pair's
ends, join it to the ground's rail, landing on both beyond their brackets.
gf180mcuD's 20 um doesn't need it, but one picture draws both PDKs' rows.

The cell abuts its neighbours on every side (Layout.abut), so every shape
keeps its margin from its edges, but for its pins and its rails: the
supplies' rails go on to its left and right edges (← →), named as ports
(@vdd, @vss), so that they are its supplies' pins there and continue into
a neighbour's rails.

The tail's gate is on the axis too, so the clock's via to it is under the
tail's column, which TAIL draws over it (pictures.md, "A run over what it
doesn't join").

The picture states that the clock's metal stands twice each layer's least
spacing from the outputs' (`TECHNIQUES`), which the lowering keeps and
finish checks: in the gates' channel, the clock's gate track and the
outputs' gate accesses, for which the lowering widens the channel
(place_strongarm), and on the axis, the clock's column and the outputs'
trunks (README.md, "The clock kept from the outputs"). The spec rewards
it with a ceiling on the clock's coupling into each output, which the
picture fails without it (strongarm_spec.py, test_coupling).
"""

from __future__ import annotations

from collections.abc import Sequence

from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    at_least,
    auto,
    layout,
    row,
    tap,
)
from ic.ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    Symmetry,
    draw,
    expand,
    half_turn,
    mirror_x,
    overlay,
    parse,
    spacing,
)

ROUTING = """
             A     I           C           G     N                E      T      F                P     H           D           J     B
top                                              ↑                       ↑                       ↑
                                                 ║@outn                  ║@clk              @outp║
above       •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•
upper       ║                                 ┏━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━•                                    ║
            ║                                 ┃  ║                       ║                       ║                                    ║
mid         ║                              •━━┛  ║                       ║                       ║  ┏━━•                              ║
            ║                              ║     ║                       ║                       ║  ┃  ║                              ║
lower       ║                              ║     •━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━┛  ║                              ║
below       •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•
            ║                              ║     ║                       ║                       ║     ║                              ║
vdd    ←───[•──────────────────────────────║─────║───────────────────────║─────── @vdd ──────────║─────║──────────────────────────────•]───→
pmos                     [  vdd.sd↑        ║     ║                       ║                       ║     ║                 ]  # M9 M7 M5 | M6 M8 M10
             •━━━━━━━━━━━[━━━• M1.d.sd↑    ║     •━━━•━━━━ outn.sd↑      ║      outp.sd↑ ━━━━•━━━•     ║   M10.d.sd↑ •━━━]━━━━━━━━━━━•
             ║                clk.g↓ •━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━• clk.g↓                ║
             ║                             •━━━━━║━━━━━━• outp.g↓        ║        outn.g↓ •━━━━━━║━━━━━•                             ║
             ║                             ║     ║                       ║                       ║     ║                             ║
             ║                             •━━━━━║━━• outp.g↑            ║            outn.g↑ •━━║━━━━━•                             ║
latch        ║                                [  ║                       ║                       ║  ]                                ║  # M3 | M4
             •━━━━━━━━━━━━━━━━━━━━━• M1.d.sd↓    ║                       ║                       ║   M10.d.sd↓ •━━━━━━━━━━━━━━━━━━━━━•
drain        ║                                   •━━━━━━━━━━• outn.sd↓   ║   outp.sd↓ •━━━━━━━━━━•                                   ║
jog          ║                 •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•                 ║
vss2     •─[─║─────────────────║─────────────────────────────────────── vss ───────────────────────────────────────║─────────────────║─]─•
pair     ┃ [ •━━━━ M1.d.sd↑    ║                                                                                   ║   M10.d.sd↑ ━━━━• ] ┃  # M1 | M2
         ┃ [ tail.sd↑ ━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━ tail.sd↑ ] ┃
         ┃                     ║                                                                                   ║                     ┃
clock    ┃                     •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•                     ┃
         ┃  inp.g↓ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•      │      •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• inn.g↓  ┃
tail     ┃                                           [            ║    clk.g    ║            ]                                           ┃  # M0 | M0
         ┃                                           [ tail.sd↓ ━━║━━━━━━•━━━━━━║━━ tail.sd↓ ]                                           ┃
         ┃                                           [ vss.sd↓    ║             ║            ]                                           ┃
vss    ←─•─[──────────────────────────────────────────────────────║── @vss ─────║──────────────────────────────────────────────────────]─•─→
                                                                  ↓@inp     @inn↓
"""

# The tail's column, from the pair's sources to the tail's, over the clock's
# via to the tail's gate, the via's m1 stub and the gate's label, all on the
# axis: a cell holds one glyph, so the column is drawn over them. Its T
# stands where ROUTING's does, and its lines follow on from the pair row's
# first, so a column inserted or deleted in ROUTING left of T, or a line from
# the pair row to the tail row's second line, is inserted or deleted in TAIL
# too. The four tracks' picture draws it over FOUR_TRACKS, whose columns
# and lines from the vdd rail down are ROUTING's, so such an edit is made in
# FOUR_TRACKS too.
TAIL = """
                                                                         T
pair
                                                                         •
                                                                         ║
                                                                         ║
                                                                         ║
                                                                         ║
                                                                         •
"""

# The schematic doesn't name the internal nodes, so they are named after a
# terminal, M1.d and M10.d, which a keyword can't write.
SYMMETRY = mirror_x(
    {"M1.d": "M10.d"},
    inp="inn",
    outp="outn",
    A="B",
    I="J",
    C="D",
    G="H",
    N="P",
    E="F",
)


def routing() -> Picture:
    """The StrongARM's picture, as draw_strongarm expands it."""
    return overlay(parse(ROUTING), parse(TAIL))


# The outputs crossing on four tracks, as the rows engine crossed them
# (decisions/authored_routing.md, "Nets that cross the axis cross on four m2
# tracks"), rather than on three levels: the parameters' other crossing
# (`output_crossing: FOUR_TRACKS`). Everything but the crossing is ROUTING's,
# and TAIL is drawn over it as over ROUTING, so an edit of ROUTING from the
# vdd rail down, or one of TAIL that ROUTING takes too, is made here too, and
# the tests fail where it isn't (strongarm_layout_test.py).
#
# Above the supply's upper track, outp rises on the lowest of four tracks
# (low) from its gates' column G to just short of the axis, steps up to the
# second, and crosses the axis on it to its trunk P; outn does the same
# turned half a turn, from its gates' column H on the highest (high), down
# to the third just right of the axis and across to its trunk N. Each also
# runs on the other's two tracks from its own columns towards the axis,
# ending at nothing (◦): on the lowest and highest at the image of the
# other's step, which mirror_x holds, and on the middle two clear of the
# other's step, at each other's image under the half turn, which holds them
# about the middle of the four tracks. So each column meets the tracks that
# its mirror image's does, and the lowest and highest tracks, next to the
# vdd tracks, are mirror images. The lowering draws each end as near its
# image as the orders allow (pictures.md, "Ends at nothing"): the steps come
# to the axis, a spacing apart, and the middle stubs a spacing short of the
# steps, with the rows engine's gaps.
#
# The block keeps it as a picture's other crossing, whose runs end at
# nothing, which the variant strongarm_four_tracks checks as the block's
# own targets check the three levels (decisions/blocks.md, "The
# StrongARM's default layout is its picture"); README.md, "The picture's
# layout", compares the two.
FOUR_TRACKS = """
             A     I           C           G     N                E      T      F                P     H           D           J     B
                                                 ↑                       ↑                       ↑
                                                 ║@outn                  ║@clk              @outp║
            •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•
high        ║                              •━━━━━║━━━━━━━━━━━━━━━━━━━━◦  ║  ┏━━━━━━━━━━━━━━━━━━━━║━━━━━•                              ║
            ║                              ║     ║                       ║  ┃                    ║     ║                              ║
            ║                              ║     •━━━━━━━━━━━━━━━━━━━━━━━║━━┛  ◦━━━━━━━━━━━━━━━━━•     ║                              ║
            ║                              ║     ║                       ║                       ║     ║                              ║
            ║                              ║     •━━━━━━━━━━━━━━━━━◦  ┏━━║━━━━━━━━━━━━━━━━━━━━━━━•     ║                              ║
            ║                              ║     ║                    ┃  ║                       ║     ║                              ║
low         ║                              •━━━━━║━━━━━━━━━━━━━━━━━━━━┛  ║  ◦━━━━━━━━━━━━━━━━━━━━║━━━━━•                              ║
            •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•
            ║                              ║     ║                       ║                       ║     ║                              ║
vdd    ←───[•──────────────────────────────║─────║───────────────────────║─────── @vdd ──────────║─────║──────────────────────────────•]───→
pmos                     [  vdd.sd↑        ║     ║                       ║                       ║     ║                 ]  # M9 M7 M5 | M6 M8 M10
             •━━━━━━━━━━━[━━━• M1.d.sd↑    ║     •━━━•━━━━ outn.sd↑      ║      outp.sd↑ ━━━━•━━━•     ║   M10.d.sd↑ •━━━]━━━━━━━━━━━•
             ║                clk.g↓ •━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━• clk.g↓                ║
             ║                             •━━━━━║━━━━━━• outp.g↓        ║        outn.g↓ •━━━━━━║━━━━━•                             ║
             ║                             ║     ║                       ║                       ║     ║                             ║
             ║                             •━━━━━║━━• outp.g↑            ║            outn.g↑ •━━║━━━━━•                             ║
latch        ║                                [  ║                       ║                       ║  ]                                ║  # M3 | M4
             •━━━━━━━━━━━━━━━━━━━━━• M1.d.sd↓    ║                       ║                       ║   M10.d.sd↓ •━━━━━━━━━━━━━━━━━━━━━•
drain        ║                                   •━━━━━━━━━━• outn.sd↓   ║   outp.sd↓ •━━━━━━━━━━•                                   ║
jog          ║                 •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•                 ║
vss2     •─[─║─────────────────║─────────────────────────────────────── vss ───────────────────────────────────────║─────────────────║─]─•
pair     ┃ [ •━━━━ M1.d.sd↑    ║                                                                                   ║   M10.d.sd↑ ━━━━• ] ┃  # M1 | M2
         ┃ [ tail.sd↑ ━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━ tail.sd↑ ] ┃
         ┃                     ║                                                                                   ║                     ┃
clock    ┃                     •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•                     ┃
         ┃  inp.g↓ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•      │      •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• inn.g↓  ┃
tail     ┃                                           [            ║    clk.g    ║            ]                                           ┃  # M0 | M0
         ┃                                           [ tail.sd↓ ━━║━━━━━━•━━━━━━║━━ tail.sd↓ ]                                           ┃
         ┃                                           [ vss.sd↓    ║             ║            ]                                           ┃
vss    ←─•─[──────────────────────────────────────────────────────║── @vss ─────║──────────────────────────────────────────────────────]─•─→
                                                                  ↓@inp     @inn↓
"""

# The block's mirror image, and the crossing's half turn about the middle
# of its four tracks, which no contacts give: the lowering keeps it where
# the tracks are.
FOUR_TRACKS_SYMMETRY: tuple[Symmetry, ...] = (
    SYMMETRY,
    half_turn(outp="outn", G="H", N="P", center="T", within=("high", "low")),
)


def four_tracks_routing() -> Picture:
    """The four tracks' picture, as draw_four_tracks expands it, under the
    tail's column as the three levels' picture draws it."""
    return overlay(parse(FOUR_TRACKS), parse(TAIL))


# The clock's metal kept twice each layer's least spacing from the
# outputs', which takes 4.8 and 14.5 % of the clock's coupling into each
# output, alike on both sides, under the spec's ceiling on it, which the
# picture fails without it (strongarm_spec.py, test_coupling; README.md,
# "The clock kept from the outputs").
TECHNIQUES = (spacing("clk", ("outp", "outn"), times=2),)

# The gap between the latch and the tap row below it, vss2, on gf180mcuD,
# stated rather than auto, as the spec's ceiling on the clock's coupling
# into each output sets it, not the routing (strongarm_spec.py,
# test_coupling; README.md, "The clock kept from the outputs"). It is the
# channel of the internal nodes, the latch's drains and the clock's jog,
# where the jog runs under the outputs' drain tracks at twice m2's least
# spacing, the least that TECHNIQUES keeps. It is 1200 nm, the gap that it
# had before, clear by 100 nm of the step below it, where a small change
# near the jog may move the coupling by 10 aF, and leaving at least the
# 1.8 aF within the ceiling that the block had before step 8c
# (decisions/blocks.md, "The StrongARM's rows are as near as its routing
# lets them, ..."). Since every first via1 on the metal of a matched
# device's net is enclosed by 0.12 um of m1 and m2 on every side (Vn.3iii
# and Vn.4iii, !317), the outputs' own among them, and the clock's columns
# stand off the pair's gates (_CLOCK_COLUMNS), the ceiling is 570 aF,
# re-derived at 1200 nm (requirements/gf180mcuD.txtpb), and the four tracks'
# 600 aF (requirements/four_tracks/): the clock couples 562.8 aF into each
# output, 7.2 aF (1.3 %) within it, and the four tracks 596.5 aF, 3.5 aF
# (0.6 %) within theirs. A change near the jog measures it again. On
# sky130A, auto keeps the coupling within its ceiling.
_LATCH_TO_TAP = {"gf180mcuD": at_least(1200)}

# The clock's metal kept three times each layer's least spacing from the
# tail's, on gf180mcuD, so that the clock's columns C and D, which rise
# from the tail's gate past the pair to the jog, stand 1.12 um either side
# of the axis, over the pair's drains, rather than 0.56 um, against the
# tail's column, over the pair's gates: there 9.33 % of each member's gate
# area was under the clock's m3, past the matching test's 1 % of no
# unrelated metal. Nothing but the orders fixes the columns' x (README.md,
# "The clock kept from the outputs"); twice the spacing would leave them
# over the gates' edges. On sky130A they run over the gates, a shortfall
# that known_violations lists (BUILD.bazel).
_CLOCK_COLUMNS = {"gf180mcuD": (spacing("clk", "tail", times=3),)}


def place_strongarm(layout: Layout) -> NativeRows:
    """The plain pair's rows, which both pictures route, as near as the
    rules let them, with a tap row between the latch and the pair (vss2),
    which holds both within sky130A's 6 um of a tap: their gaps are auto,
    which each lowering widens to the room that its routing needs, top to
    bottom none above the PMOS row, whose tracks are over it; the gates'
    channel, as tall as the clock's spacing from the outputs (TECHNIQUES)
    and the matched heads' first vias need; the internal nodes', the
    latch's drains' and the clock's jog, at least _LATCH_TO_TAP; none
    between vss2 and the pair, whose tracks are over it; the tail's clock
    and, below it, the inputs' jogs; and none for the tail's straps
    (`Layout.native_rows` gives the rows as drawn)."""
    return layout.place_rows(
        tap("vdd", name="vdd"),
        row("M9 M7 M5 | M6 M8 M10", name="pmos", sd="up"),
        row("M3 | M4", name="latch", sd="down"),
        tap("vss", name="vss2"),
        row("M1 | M2", name="pair", sd="up"),
        row("M0 | M0", name="tail", sd="down"),
        tap("vss", name="vss"),
        gaps=[
            auto,
            auto,
            _LATCH_TO_TAP.get(layout.pdk.name, auto),
            auto,
            auto,
            auto,
        ],
    )


def draw_from_picture(
    p: StrongArmParameters,
    layout: Layout,
    picture: Picture,
    symmetry: Sequence[Symmetry],
) -> Drawn:
    """Place the StrongARM's rows (`place_strongarm`) and route them from
    ``picture``, with the declarations ``symmetry``, to abut its
    neighbours, its inputs' pins where the parameters state (`pins`), if
    they do. Both pictures, the three levels' and the four tracks', state
    the clock kept from the outputs (TECHNIQUES), which the spec's ceiling
    on its coupling asks (strongarm_spec.py), and on gf180mcuD its columns
    off the pair's gates (_CLOCK_COLUMNS)."""
    native = place_strongarm(layout)
    layout.abut("top", "bottom", "left", "right")
    layout.pins_at(p.pins)
    expansion = expand(
        picture,
        native,
        name="strongarm",
        symmetry=symmetry,
        techniques=(*TECHNIQUES, *_CLOCK_COLUMNS.get(layout.pdk.name, ())),
    )
    return draw(layout, expansion, native)


def draw_strongarm(p: StrongArmParameters, layout: Layout) -> Drawn:
    """Draw the plain pair from its picture, to abut its neighbours, its
    inputs' pins where the parameters state (`pins`), if they do. The
    picture chooses the pins (the outputs' reaching the top edge, one each,
    and the inputs' the bottom) and the outputs' crossing."""
    # The clock's columns C and D rise from the tail's gate within the
    # pair's brackets to the jog, so the picture can't state clear("pair"):
    # expand refuses it, naming the two columns' cells
    # (ic/framework_tests/strongarm_picture_test.py). On sky130A they run
    # over the pair's gates, its shortfall of "no unrelated metal" in its
    # matching test (BUILD.bazel); on gf180mcuD the clock's spacing from the
    # tail's metal stands them between them (_CLOCK_COLUMNS).
    return draw_from_picture(p, layout, routing(), [SYMMETRY])


def draw_four_tracks(p: StrongArmParameters, layout: Layout) -> Drawn:
    """Draw the plain pair from the four tracks' picture, to abut its
    neighbours with its inputs' pins where the parameters state, as the
    three levels' picture does. It chooses the pins as that picture does."""
    return draw_from_picture(p, layout, four_tracks_routing(), FOUR_TRACKS_SYMMETRY)


@layout(schematic=strongarm)
def strongarm_layout(p: StrongArmParameters, layout: Layout) -> None:
    """The plain-pair StrongARM, routed from its picture, its outputs
    crossing on three levels, or on four tracks where the parameters choose
    (`output_crossing`), to abut its neighbours."""
    if p.output_crossing == StrongArmParameters.FOUR_TRACKS:
        draw_four_tracks(p, layout)
    elif p.output_crossing == StrongArmParameters.THREE_LEVELS:
        draw_strongarm(p, layout)
    else:
        raise LayoutError(
            f"output_crossing {p.output_crossing} is no crossing that the "
            "StrongARM's layout draws: THREE_LEVELS or FOUR_TRACKS"
        )
