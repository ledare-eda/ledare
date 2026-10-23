"""The StrongARM's routing with its outputs crossing on four tracks, as
the rows engine crosses them (decisions/rows.md, "Nets that cross the axis
cross on four m2 tracks"): an alternative to strongarm_picture.py, which
crosses them on three levels. Everything but the crossing is that
picture's.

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
"""

from __future__ import annotations

from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParams
from ic.blocks.strongarm.strongarm_picture import (
    SYMMETRY,
    place_strongarm,
    undrawn,
)
from ic.ledare.layout.layout import Layout, LayoutError, layout
from ic.ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    Symmetry,
    draw,
    expand,
    half_turn,
    parse,
)

FOUR_TRACKS = """
          A     I           C           G     N                       T                       P     H           D           J     B
                                              ↑                       ↑                       ↑
                                              ║@outn                  ║@clk              @outp║
         •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•
high     ║                              •━━━━━║━━━━━━━━━━━━━━━━━━━━◦  ║  ┏━━━━━━━━━━━━━━━━━━━━║━━━━━•                              ║
         ║                              ║     ║                       ║  ┃                    ║     ║                              ║
         ║                              ║     •━━━━━━━━━━━━━━━━━━━━━━━║━━┛  ◦━━━━━━━━━━━━━━━━━•     ║                              ║
         ║                              ║     ║                       ║                       ║     ║                              ║
         ║                              ║     •━━━━━━━━━━━━━━━━━◦  ┏━━║━━━━━━━━━━━━━━━━━━━━━━━•     ║                              ║
         ║                              ║     ║                    ┃  ║                       ║     ║                              ║
low      ║                              •━━━━━║━━━━━━━━━━━━━━━━━━━━┛  ║  ◦━━━━━━━━━━━━━━━━━━━━║━━━━━•                              ║
         •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•
         ║                              ║     ║                       ║                       ║     ║                              ║
vdd     [•──────────────────────────────║─────║───────────────────────║──────── vdd ──────────║─────║──────────────────────────────•]
pmos                  [  vdd.sd↑ @vdd   ║     ║                       ║                       ║     ║                 ]  # M9 M7 M5 | M6 M8 M10
          •━━━━━━━━━━━[━━━• M1.d.sd↑    ║     •━━━•━━━━ outn.sd↑      ║      outp.sd↑ ━━━━•━━━•     ║   M10.d.sd↑ •━━━]━━━━━━━━━━━•
          ║                clk.g↓ •━━━━━║━━━━━║━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━║━━━━━║━━━━━• clk.g↓                ║
          ║                             •━━━━━║━━━━━━• outp.g↓        ║        outn.g↓ •━━━━━━║━━━━━•                             ║
          ║                             ║     ║                       ║                       ║     ║                             ║
          ║                             •━━━━━║━━• outp.g↑            ║            outn.g↑ •━━║━━━━━•                             ║
latch     ║                                [  ║                       ║                       ║  ]                                ║  # M3 | M4
          •━━━━━━━━━━━━━━━━━━━━━• M1.d.sd↓    ║                       ║                       ║   M10.d.sd↓ •━━━━━━━━━━━━━━━━━━━━━•
          ║                                   •━━━━━━━━━━• outn.sd↓   ║   outp.sd↓ •━━━━━━━━━━•                                   ║
          ║                 •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•                 ║
pair    [ •━━━━ M1.d.sd↑    ║                                                                                   ║   M10.d.sd↑ ━━━━• ]  # M1 | M2
        [ tail.sd↑ ━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━ tail.sd↑ ]
                            •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•
                • inp.g↓                                              ║ │                                            inn.g↓ •
tail            ║                                    [                ║clk.g           ]                                    ║  # M0 | M0
                ║                                    [  tail.sd↓ ━━━━━•━━━━━ tail.sd↓  ]                                    ║
                ║                                    [  vss.sd↓ @vss                   ]                                    ║
vss     [───────║────────────────────────────────────────────────── vss ────────────────────────────────────────────────────║───────]
                ↓@inp                                                                                                   @inn↓
"""

# The block's mirror image, and the crossing's half turn about the middle
# of its four tracks, which no contacts give: the lowering keeps it where
# the tracks are.
DECLARATIONS: tuple[Symmetry, ...] = (
    SYMMETRY,
    half_turn(outp="outn", G="H", N="P", center="T", within=("high", "low")),
)


def routing() -> Picture:
    """The four tracks' picture, as draw_four_tracks expands it."""
    return parse(FOUR_TRACKS)


def draw_four_tracks(p: StrongArmParams, layout: Layout) -> Drawn:
    """Draw the plain pair from the four tracks' picture, which chooses the
    pins as the three levels' picture does, and refuses the parameters that
    choose others for the rows engine (`undrawn`), but takes FOUR_TRACKS
    for the outputs' crossing, which it draws."""
    found = undrawn(p, layout.pdk.name, crossing="four_tracks")
    if found:
        raise LayoutError(
            "the StrongARM drawn with four tracks doesn't draw "
            + "; ".join(found)
            + "; the rows-engine layout does "
            "(--layout=ic.blocks.strongarm.strongarm_layout:strongarm_layout)"
        )
    native = place_strongarm(layout)
    expansion = expand(routing(), native, name="strongarm", symmetry=DECLARATIONS)
    return draw(layout, expansion, native)


@layout(schematic=strongarm)
def strongarm_four_tracks_layout(p: StrongArmParams, layout: Layout) -> None:
    """The plain-pair StrongARM, its outputs crossing on four tracks."""
    draw_four_tracks(p, layout)
