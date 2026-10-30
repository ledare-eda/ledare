"""The StrongARM's alternative layout: the plain pair's rows, placed as the
default places them (`place_strongarm`, in strongarm_layout.py), routed from
a picture whose outputs cross on four tracks, as the rows engine crossed
them (decisions/authored_routing.md, "Nets that cross the axis cross on
four m2 tracks"), rather than on three levels. Everything but the crossing is the
default's picture's, ROUTING's, and the default's TAIL is drawn over it as
over ROUTING; it states the default's techniques too (TECHNIQUES). So an
edit of ROUTING from the vdd rail down, or one of TAIL that ROUTING takes
too, is made in FOUR_TRACKS too (strongarm_layout.py, TAIL), and the
tests fail where it isn't (strongarm_layout_test.py).

Above the supply's upper track, outp rises on the lowest of four tracks
(low) from its gates' column G to just short of the axis, steps up to the
second, and crosses the axis on it to its trunk P; outn does the same
turned half a turn, from its gates' column H on the highest (high), down
to the third just right of the axis and across to its trunk N. Each also
runs on the other's two tracks from its own columns towards the axis,
ending at nothing (◦): on the lowest and highest at the image of the
other's step, which mirror_x holds, and on the middle two clear of the
other's step, at each other's image under the half turn, which holds them
about the middle of the four tracks. So each column meets the tracks that
its mirror image's does, and the lowest and highest tracks, next to the
vdd tracks, are mirror images. The lowering draws each end as near its
image as the orders allow (pictures.md, "Ends at nothing"): the steps come
to the axis, a spacing apart, and the middle stubs a spacing short of the
steps, with the rows engine's gaps.

The block keeps it as a picture's other crossing, whose runs end at
nothing (decisions/blocks.md, "The StrongARM's default layout is its
picture"); README.md, "The picture's layout", compares it with the three
levels. strongarm_layout_test.py tests it beside the default (and
ic/framework_tests/strongarm_picture_test.py tests Ledare on it), and
:strongarm_four_tracks_check_test_<pdk>, :strongarm_four_tracks_matching_test_<pdk>
and :strongarm_four_tracks_layout_golden check it as the block's own
targets check the default.
"""

from __future__ import annotations

from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_layout import SYMMETRY, TAIL, draw_from_picture
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ic.ledare.layout.layout import Layout, layout
from ic.ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    Symmetry,
    half_turn,
    overlay,
    parse,
)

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


def draw_four_tracks(p: StrongArmParameters, layout: Layout) -> Drawn:
    """Draw the plain pair from the four tracks' picture, to abut its
    neighbours with its inputs' pins where the parameters state, as the
    three levels' picture does. It chooses the pins as that picture does."""
    return draw_from_picture(p, layout, four_tracks_routing(), FOUR_TRACKS_SYMMETRY)


@layout(schematic=strongarm)
def strongarm_four_tracks_layout(p: StrongArmParameters, layout: Layout) -> None:
    """The plain-pair StrongARM, its outputs crossing on four tracks."""
    draw_four_tracks(p, layout)
