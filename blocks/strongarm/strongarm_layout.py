"""The StrongARM's layout: the plain pair's rows, routed from a picture
whose outputs cross on three levels (`strongarm_layout`), or, where the
parameters choose (`output_crossing: FOUR_TRACKS`, which the variant
strongarm_four_tracks sets), on four tracks (FOUR_TRACKS, below). Both
place the same rows (`place_strongarm`) and draw their pictures with the
tail's column (TAIL) and the declarations (SYMMETRY), as
`draw_from_picture` draws both.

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

The internal nodes' columns (A, B) rise from the pair's outermost drains,
join the latch's sources on the way, and step in, in the gates' channel,
to columns that land on the internal nodes' tracks in the PMOS row,
between its contacts on that node: the row is longer than the pair's
drains reach on gf180mcuD (5.45 against 5.10 um from the axis) and
shorter on sky130A, so the picture states no order between them.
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
(docs/proposals/done/signoff.md, decision 4): with the ground's tap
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

Each reset switch's dummy switch stands beside it in the PMOS row, sharing
its node's diffusion, stepped where their widths differ (`~`, layout.md,
"Rows"): MD9 at M9's outer end, on the internal node, and MD7 between M7
and M5, whose drains share the output's. On gf180mcuD M7 and M8 are two
fingers, so that their dummies, half as wide, are one finger as wide as
theirs, and no group of the row is narrower than both its neighbours, a
U of diffusion (GF180MCU's SH.6), though M7's first finger and MD7, one
width, make a run narrower than M9 and M5 either side, a notch 0.2 um
deep, which the guideline deck leaves to visual review. M7's second
finger shares M5's source at the axis, its drain facing the other
output's (pmos_row; README.md, "Dummy switches"). The internal nodes' tracks in the row take the
dummies' contacts with the switches' drains (M1.d.sd, M10.d.sd).
clkb, the clock's
complement, which gates the dummies, rises on two columns at the row's
ends (K, L), mirror images, each over the vdd rail to the top edge as a
pin of its own, and joins the dummies' gates on a track below the
clock's in the gates' channel.

The picture keeps the clock's metal no further from the outputs' than the
rules ask: clkb's track, between the clock's and the outputs' in the
gates' channel, takes most of the field that a spacing would, so twice
the least spacing took only 4.2 to 4.5 aF of the clock's coupling into
each output (README.md, "The clock and the outputs").
"""

from __future__ import annotations

from collections.abc import Sequence

from blocks.strongarm.strongarm import strongarm
from blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ledare.layout.layout import (
    Gap,
    Layout,
    LayoutError,
    NativeRows,
    auto,
    layout,
    least_spaces,
    row,
    tap,
)
from ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    Symmetry,
    draw,
    expand,
    half_turn,
    mirror_x,
    no_end_pads,
    overlay,
    parse,
    spacing,
)

ROUTING = """
           K   A     I                      C           G     N                E      T      F                P     H           D                      J     B   L
top        ↑                                                  ↑                       ↑                       ↑                                                  ↑
           ║@clkb                                             ║@outn                  ║@clk              @outp║                                             @clkb║
above      ║  •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•  ║
upper      ║  ║                                            ┏━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━•                                               ║  ║
           ║  ║                                            ┃  ║                       ║                       ║                                               ║  ║
mid        ║  ║                                         •━━┛  ║                       ║                       ║  ┏━━•                                         ║  ║
           ║  ║                                         ║     ║                       ║                       ║  ┃  ║                                         ║  ║
lower      ║  ║                                         ║     •━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━┛  ║                                         ║  ║
below      ║  •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•  ║
           ║  ║                                         ║     ║                       ║                       ║     ║                                         ║  ║
vdd    ←───║─[•─────────────────────────────────────────║─────║───────────────────────║─────── @vdd ──────────║─────║─────────────────────────────────────────•]─║───→
pmos       ║               [             vdd.sd↑        ║     ║                       ║                       ║     ║                            ]               ║  # pmos_row: MD9 M9 M7 MD7 M5 (M7) | (M8) M6 MD8 M8 M10 MD10
           ║               [ M1.d.sd↑━━◆━M1.d.sd↑       ║     •━━━•━━━━ outn.sd↑      ║      outp.sd↑ ━━━━•━━━•     ║      M10.d.sd↑━◆━M10.d.sd↑ ]               ║
           ║                           ║   clk.g↓━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━clk.g↓   ║                           ║
           •━━━━━•clkb.g↓━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━clkb.g↓•━━━━━•
                                       ║                •━━━━━║━━━━━━• outp.g↓        ║        outn.g↓ •━━━━━━║━━━━━•                ║
               •━━━━━━━━━━━━━━━━━━━━━━━•                ║     ║                       ║                       ║     ║                •━━━━━━━━━━━━━━━━━━━━━━━•
               ║                                        •━━━━━║━━• outp.g↑            ║            outn.g↑ •━━║━━━━━•                                        ║
latch          ║                                           [  ║                       ║                       ║  ]                                           ║  # M3 | M4
               •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• M1.d.sd↓    ║                       ║                       ║   M10.d.sd↓ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•
drain          ║                                              •━━━━━━━━━━• outn.sd↓   ║   outp.sd↓ •━━━━━━━━━━•                                              ║
jog            ║                            •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•                            ║
vss2     •───[─║────────────────────────────║─────────────────────────────────────── vss ───────────────────────────────────────║────────────────────────────║─]───•
pair     ┃   [ •━━━━ M1.d.sd↑               ║                                                                                   ║              M10.d.sd↑ ━━━━• ]   ┃  # M1 | M2
         ┃   [ tail.sd↑ ━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━ tail.sd↑ ]   ┃
         ┃                                  ║                                                                                   ║                                  ┃
clock    ┃                                  •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•                                  ┃
         ┃    inp.g↓ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•      │      •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• inn.g↓    ┃
tail     ┃                                                        [            ║    clk.g    ║            ]                                                        ┃  # M0 | M0
         ┃                                                        [ tail.sd↓ ━━║━━━━━━•━━━━━━║━━ tail.sd↓ ]                                                        ┃
         ┃                                                        [ vss.sd↓    ║             ║            ]                                                        ┃
vss    ←─•───[─────────────────────────────────────────────────────────────────║── @vss ─────║─────────────────────────────────────────────────────────────────]───•─→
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
    K="L",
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
           K   A     I                      C           G     N                E      T      F                P     H           D                      J     B   L
           ↑                                                  ↑                       ↑                       ↑                                                  ↑
           ║@clkb                                             ║@outn                  ║@clk              @outp║                                             @clkb║
           ║  •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•  ║
high       ║  ║                                         •━━━━━║━━━━━━━━━━━━━━━━━━━━◦  ║  ┏━━━━━━━━━━━━━━━━━━━━║━━━━━•                                         ║  ║
           ║  ║                                         ║     ║                       ║  ┃                    ║     ║                                         ║  ║
           ║  ║                                         ║     •━━━━━━━━━━━━━━━━━━━━━━━║━━┛  ◦━━━━━━━━━━━━━━━━━•     ║                                         ║  ║
           ║  ║                                         ║     ║                       ║                       ║     ║                                         ║  ║
           ║  ║                                         ║     •━━━━━━━━━━━━━━━━━◦  ┏━━║━━━━━━━━━━━━━━━━━━━━━━━•     ║                                         ║  ║
           ║  ║                                         ║     ║                    ┃  ║                       ║     ║                                         ║  ║
low        ║  ║                                         •━━━━━║━━━━━━━━━━━━━━━━━━━━┛  ║  ◦━━━━━━━━━━━━━━━━━━━━║━━━━━•                                         ║  ║
           ║  •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•  ║
           ║  ║                                         ║     ║                       ║                       ║     ║                                         ║  ║
vdd    ←───║─[•─────────────────────────────────────────║─────║───────────────────────║─────── @vdd ──────────║─────║─────────────────────────────────────────•]─║───→
pmos       ║               [             vdd.sd↑        ║     ║                       ║                       ║     ║                            ]               ║  # pmos_row: MD9 M9 M7 MD7 M5 (M7) | (M8) M6 MD8 M8 M10 MD10
           ║               [ M1.d.sd↑━━◆━M1.d.sd↑       ║     •━━━•━━━━ outn.sd↑      ║      outp.sd↑ ━━━━•━━━•     ║      M10.d.sd↑━◆━M10.d.sd↑ ]               ║
           ║                           ║   clk.g↓━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━clk.g↓   ║                           ║
           •━━━━━•clkb.g↓━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━clkb.g↓•━━━━━•
                                       ║                •━━━━━║━━━━━━• outp.g↓        ║        outn.g↓ •━━━━━━║━━━━━•                ║
               •━━━━━━━━━━━━━━━━━━━━━━━•                ║     ║                       ║                       ║     ║                •━━━━━━━━━━━━━━━━━━━━━━━•
               ║                                        •━━━━━║━━• outp.g↑            ║            outn.g↑ •━━║━━━━━•                                        ║
latch          ║                                           [  ║                       ║                       ║  ]                                           ║  # M3 | M4
               •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• M1.d.sd↓    ║                       ║                       ║   M10.d.sd↓ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•
drain          ║                                              •━━━━━━━━━━• outn.sd↓   ║   outp.sd↓ •━━━━━━━━━━•                                              ║
jog            ║                            •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•                            ║
vss2     •───[─║────────────────────────────║─────────────────────────────────────── vss ───────────────────────────────────────║────────────────────────────║─]───•
pair     ┃   [ •━━━━ M1.d.sd↑               ║                                                                                   ║              M10.d.sd↑ ━━━━• ]   ┃  # M1 | M2
         ┃   [ tail.sd↑ ━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━ tail.sd↑ ]   ┃
         ┃                                  ║                                                                                   ║                                  ┃
clock    ┃                                  •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•                                  ┃
         ┃    inp.g↓ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•      │      •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• inn.g↓    ┃
tail     ┃                                                        [            ║    clk.g    ║            ]                                                        ┃  # M0 | M0
         ┃                                                        [ tail.sd↓ ━━║━━━━━━•━━━━━━║━━ tail.sd↓ ]                                                        ┃
         ┃                                                        [ vss.sd↓    ║             ║            ]                                                        ┃
vss    ←─•───[─────────────────────────────────────────────────────────────────║── @vss ─────║─────────────────────────────────────────────────────────────────]───•─→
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


# The clock's metal kept three times each layer's least spacing from the
# tail's, on gf180mcuD, so that the clock's columns C and D, which rise
# from the tail's gate past the pair to the jog, stand 1.12 um either side
# of the axis, over the pair's drains, rather than 0.56 um, against the
# tail's column, over the pair's gates: there 9.33 % of each member's gate
# area was under the clock's m3, past the matching test's 1 % of no
# unrelated conductors. Nothing but the orders fixes the columns' x (README.md,
# "The clock and the outputs"); twice the spacing would leave them
# over the gates' edges. On sky130A they run over the gates, a shortfall
# that known_violations lists (BUILD.bazel).
_CLOCK_COLUMNS = {"gf180mcuD": (spacing("clk", "tail", times=3),)}

# On gf180mcuD three m3 lines end between inp's and inn's pins, where the
# parameters state them 1.18 um apart: the clock's columns E and F over the
# pins, inp's and inn's, and the tail's spine between them. At the relaxed
# space they leave no room for the end pads that DMF.5 asks, which the
# lowering would keep (decisions/authored_routing.md, "The lowering keeps
# the room of the end pad ..."; README.md, "The clock and the outputs").
_END_PADS = {
    "gf180mcuD": (
        no_end_pads(
            ("inp", "tail", "inn"),
            layers="m3",
            at=(
                "pair.tail.sd.collect.via3",
                "tail.tail.sd.collect.spine",
                "via.E.clock+1",
                "via.F.clock+1",
            ),
            why=(
                "inp's, the tail's and inn's m3 lines end between inp's and "
                "inn's pins, 1.18 um apart, with no room for their end pads"
            ),
        ),
        # The ends of M1's and M10's drain collectors over the pair, whose
        # rooms of end pads stand above the tail's collector, which then has
        # no room for its second cuts with the pair at the least from vss2
        # (_GAPS): all four are needed for every connection to keep two cuts
        # (the user's decision, 2026-11-19).
        no_end_pads(
            ("M1.d", "M10.d"),
            layers="m2",
            at=(
                "pair.M1.d.sd.collect.via0",
                "pair.M1.d.sd.collect.via2",
                "pair.M10.d.sd.collect.via0",
                "pair.M10.d.sd.collect.via2",
            ),
            why=(
                "M1's and M10's drain collectors' ends stand over the tail's "
                "collector, whose second cuts need their rooms with the pair "
                "at the least from vss2, its sources within 0.39 um of it"
            ),
        ),
    )
}

# On gf180mcuD the PMOS row's steps keep the least wider-gate region that
# DFM.11 relaxes: each of its ten steps would move its drains outward from
# the pair's, 90 nm at M7's and M5's, and the picture stands the rows at
# their x and the columns that join their drains (A, I) over both, which
# then can't keep their m3 apart (decisions/layout_library.md, "The layout
# draws two nets' metal at Ledare's relaxed space ...").
_LEAST_ROWS = {
    "gf180mcuD": (
        least_spaces(
            layers="diff",
            why=(
                "the picture keeps every row's x and joins the PMOS row's "
                "drains to the pair's by columns over both, which DFM.11's "
                "longer step regions in the PMOS row would move 90 nm apart"
            ),
        ),
    )
}


# The PMOS row, by the output reset switches' fingers. In one finger, M7
# shares vdd with M9 on one side and its drain with its dummy on the other,
# MD7, which shares the output's diffusion with M5's drain. Two fingers have
# both ends on one net, so M7's stand either side of MD7 and M5, one beside
# M9 on vdd and one at the axis, beside M5's source, its drain facing the
# other output's. The two-finger row draws no group narrower than both its
# neighbours, a U of diffusion that GF180MCU's SH.6 advises against, which
# gf180mcuD's parameters choose; sky130A's M7 and M8 are one finger, as in
# two its layout's decisions follow the one before by over 1 mV at fs,
# 125 C and a common mode of 0.8, which its schematic's don't (README.md,
# "Dummy switches").
_PMOS_ROWS = (
    "MD9 ~ M9 ~ M7 ~ MD7 ~ M5 | M6 ~ MD8 ~ M8 ~ M10 ~ MD10",
    "MD9 ~ M9 ~ M7 ~ MD7 ~ M5 ~ M7 | M8 ~ M6 ~ MD8 ~ M8 ~ M10 ~ MD10",
)


def pmos_row(p: StrongArmParameters) -> str:
    """The PMOS row for the output reset switches' fingers: M7 in one place
    for an odd number of them, and in two for an even one, which place_rows
    refuses where each place's would have both ends on one net."""
    return _PMOS_ROWS[(p.reset.fingers * p.reset.multiplier + 1) % 2]


# The gaps between the rows, by PDK, top to bottom; omitted, each `auto`. On
# gf180mcuD the gap between vss2 and the pair pinned at the least that the
# rules let: auto, the solve derived it 30 nm wider for the rooms of the
# end pads that the lowering keeps (decisions/authored_routing.md, "The
# lowering keeps the room of the end pad ..."), the tail's collector's
# second cuts' room, which stood M1's and M2's sources 0.42 um from vss2,
# past the 0.39 um of a tap row stacked beside their row (GF180MCU 14.3.4
# item 3, a guideline); at the least, M1's and M10's drain collectors' ends
# go without their rooms (_END_PADS), so that every connection keeps two
# cuts.
_GAPS: dict[str, tuple[Gap, ...]] = {
    "gf180mcuD": (auto, auto, auto, 0, auto, auto),
}


def place_strongarm(p: StrongArmParameters, layout: Layout) -> NativeRows:
    """The plain pair's rows, which both pictures route, as near as the
    rules let them, with a tap row between the latch and the pair (vss2),
    which holds both within sky130A's 6 um of a tap: their gaps are auto,
    which each lowering widens to the room that its routing needs, top to
    bottom none above the PMOS row, whose tracks are over it; the gates'
    channel, as tall as its tracks and the matched heads' first vias need;
    the internal nodes', the latch's drains' and the clock's jog; none
    between vss2 and the pair, whose tracks are over it; the tail's clock
    and, below it, the inputs' jogs; and none for the tail's straps
    (`Layout.native_rows` gives the rows as drawn). On gf180mcuD the PMOS
    row's steps keep the least wider-gate region (_LEAST_ROWS), and the
    pair stands at the least from vss2 (_GAPS)."""
    layout.state(*_LEAST_ROWS.get(layout.pdk.name, ()))
    return layout.place_rows(
        tap("vdd", name="vdd"),
        row(pmos_row(p), name="pmos", sd="up"),
        row("M3 | M4", name="latch", sd="down"),
        tap("vss", name="vss2"),
        row("M1 | M2", name="pair", sd="up"),
        row("M0 | M0", name="tail", sd="down"),
        tap("vss", name="vss"),
        gaps=_GAPS.get(layout.pdk.name, ()),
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
    on gf180mcuD the clock's columns off the pair's gates
    (_CLOCK_COLUMNS), and the m3 lines between the inputs' pins and the
    ends of M1's and M10's drain collectors without their end pads' room
    (_END_PADS)."""
    native = place_strongarm(p, layout)
    layout.abut("top", "bottom", "left", "right")
    layout.pins_at(p.pins)
    expansion = expand(
        picture,
        native,
        name="strongarm",
        symmetry=symmetry,
        techniques=(
            *_CLOCK_COLUMNS.get(layout.pdk.name, ()),
            *_END_PADS.get(layout.pdk.name, ()),
        ),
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
    # (framework_tests/strongarm_picture_test.py). On sky130A they run
    # over the pair's gates, its shortfall of "no unrelated conductors" in its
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
