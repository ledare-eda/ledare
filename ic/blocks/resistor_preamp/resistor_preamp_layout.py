"""The resistor-load preamplifier's layout: its rows, placed natively
(`place_resistor_preamp`), routed from a picture, ROUTING, with ibias's
column drawn over it from the replica's drains to the reference's gate,
COLUMNS, and vdd's joints over the loads' upper terminals, HEADS.

The rows, top to bottom, are the ones that the rows engine drew for the
parameter file's circuit (README.md, "Layout"), with the loads as a row of
their own above them: the loads, `R1 | R2`, a mirrored row of resistors
on the axis with their substrate tap below them; a substrate tap; the
input pair as a cross-coupled quad, `M1 M2 | M1 M2` over `M2 M1 | M2 M1`,
with a tap between its rows; a tap; the replica, `M6 | M7`; the
reference, `M5 | M5`; a tap; and the tail, `M0 | M0` in two rows with a
tap between them and one below. Every row of transistors has a dummy at
each end, as the rows engine drew them.

Each side has a column for each output and each input, all beside the
quad, so that no other net's metal covers its gates (`clear`): on the
left, from the edge in, H (outp), E (inp), G (outn) and F (inn), an
input between the two outputs, whose coupling counts twice in their
difference. The quad's drains escape up, two of each place, each
labelled on its own (a stub), joined in pairs on m2 tracks to their
side's columns in the channel above their row, one output's track each
side of the track that collects the row's sources, which stands between
them; its gates escape down, accessed one a place, to tracks to the
inputs' columns in the channel below. Above the upper tap the sides'
columns cross the axis, each pair on four m2 tracks, the outputs on o3
to o0 and the inputs below them on i3 to i0: outn runs from G on o2
across the axis, steps up just right of it to o3 and goes on to K; outp
does the same turned half a turn, from H on o0 to M; each runs on the
other's tracks from its columns towards the axis, ending at nothing (◦).
The inputs cross alike, inn from F to I and inp from E to J. The
replica's gates join E and I.

Each of the loads' terminals is left on m2 by two vias that land on it,
one each side of its label, a cut of via1 each, so that each cut carries
about one strip's current, half of what one would, as a cut of via1 or
an m1 run would carry more than SKY130's limit where the whole tail runs
through one load (README.md, "Electromigration"). The loads' upper
terminals, on vdd, join each other and the vdd straps at the edges (V
and W) by one m2 run through their landings; HEADS joins each terminal's
two over its label, so that the run goes on unbroken from strap to
strap. The parameters state its width (`vdd_width`, `techniques`). The
loads' lower terminals join the outputs' pins, G and M, which go on to
the top edge, where the schematic joins the outputs, each by two m2
runs, one from each landing, on lines of their own, as the label stands
between the landings: two runs at m2's least width share the current
that one would carry over its limit. The loads' rail, their
body, has a via at each end, fed on m2 to vss's straps, S and U, which
stand over the quad and land on every tap's rail. The tail's columns, A
and B, land (◆) on the tracks that collect the quad's sources, above
each of its rows, and the tail rows' drains, above the upper one and
below the lower one, whose gates face each other across the tap between
them. The replica's drains collect on a track whose spine is ibias's
column on the axis, X, which joins the reference's and the tail rows'
gates on its way to the bottom edge; the replica's sources collect on a
track below it, which the reference's drain joins by a stub on the axis,
under X, which COLUMNS draws over them. The inputs' pins, F and J, reach
the bottom edge.

The picture labels each drain of the quad on its own, as no collector
takes one side of a row's bundle (gap 20 of
ic/ledare/docs/proposals/routing_pictures.md), and stands the tail's
columns beside the replica, landing on the tail rows' tracks, and the
reference's drain on the middle one of the replica's sources: so it draws
the parameter file's tail ratio, eight, and finger counts, sixteen of
each input transistor, four a place, two of the reference's and of each
replica transistor and sixteen of the tail, and two strips a load or
more, as two vias land on each of a load's terminals; it refuses others
by name (`drawable`).
"""

from __future__ import annotations

from ic.blocks.resistor_preamp.resistor_preamp import resistor_preamp
from ic.blocks.resistor_preamp.resistor_preamp_pb2 import ResistorPreampParameters
from ic.ledare import units
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    layout,
    resistors,
    row,
    tap,
)
from ic.ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    Stated,
    clear,
    draw,
    expand,
    half_turn,
    mirror_x,
    overlay,
    parse,
    width,
)

ROUTING = """
                V     H     E     G     F      S                              A                               X                               B                              U      J     M     I     K     W
top             ↑                 ↑            ↑                                                                                                                             ↑            ↑                 ↑
                ║@vdd↕            ║@outn       ║@vss↕                                                                                                                   @vss↕║       @outp║            @vdd↕║
loads           •━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━[━━━•R1.a•━━━━━━━━━•R2.a•━━━]━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━•
                ║                 ║            ║                                                [                           ]                                                ║            ║                 ║
                ║                 •━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━[━━━━━━━━┓         ┏━━━━━━━━]━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━•                 ║
                ║                 ║            ║                                                [        ┃         ┃        ]                                                ║            ║                 ║
                ║                 •━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━[━━━•R1.b•         •R2.b•━━━]━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━•                 ║
                ║                 ║            •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━[•────────── vss ──────────•]━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•            ║                 ║
o3              ║     •━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━◦     ┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━•     ║
                ║     ║           ║            ║                                                                 ┃                                                           ║            ║           ║     ║
o2              ║     ║           •━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛  ◦━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━•           ║     ║
                ║     ║           ║            ║                                                                                                                             ║            ║           ║     ║
o1              ║     ║           •━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━◦  ┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━•           ║     ║
                ║     ║           ║            ║                                                           ┃                                                                 ║            ║           ║     ║
o0              ║     •━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛     ◦━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━•     ║
i3              ║     ║     •━━━━━║━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━◦     ┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━║━━━━━•     ║     ║
                ║     ║     ║     ║            ║                                                                 ┃                                                           ║            ║     ║     ║     ║
i2              ║     ║     ║     ║     •━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛  ◦━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━•     ║     ║     ║     ║
                ║     ║     ║     ║     ║      ║                                                                                                                             ║      ║     ║     ║     ║     ║
i1              ║     ║     ║     ║     •━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━◦  ┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━•     ║     ║     ║     ║
                ║     ║     ║     ║     ║      ║                                                           ┃                                                                 ║      ║     ║     ║     ║     ║
i0              ║     ║     •━━━━━║━━━━━║━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛     ◦━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━║━━━━━║━━━━━•     ║     ║
upper           ║     ║     ║     ║     ║   [──•──────────────────────────────────────────────────────────────────────── vss ────────────────────────────────────────────────•──]   ║     ║     ║     ║     ║
                ║     •━━━━━║━━━━━║━━━━━║━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━•                       •━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━║━━━━━║━━━━━║━━━━━•     ║
                ║     ║     ║     ║     ║      ║ tail.sd↑ ━━━━━━━━━━━━━━━━━━━━◆━━━━━━━┿━━━━━━━━━━━┿━━━━━━━━━━━━━━━━━━━━━━━┿━━━━━━━━━━━┿━━━━━━━◆━━━━━━━━━━━━━━━━━━━━ tail.sd↑ ║      ║     ║     ║     ║     ║
                ║     ║     ║     •━━━━━║━━━━━━║━━━━━━━━━━━━•━━━━━━━━━•       ║       │           │                       │           │       ║       •━━━━━━━━━•━━━━━━━━━━━━║━━━━━━║━━━━━•     ║     ║     ║
                ║     ║     ║     ║     ║      ║            │         │       ║       │           │                       │           │       ║       │         │            ║      ║     ║     ║     ║     ║
quad1           ║     ║     ║     ║     ║   [  ║         outn.sd   outn.sd    ║    outp.sd     outp.sd                 outn.sd     outn.sd    ║    outp.sd   outp.sd         ║  ]   ║     ║     ║     ║     ║
                ║     ║     ║     ║     ║   [  ║  vss.g↓                      ║                                                               ║                              ║  ]   ║     ║     ║     ║     ║
                ║     ║     •━━━━━║━━━━━║━━━━━━║━━━━━━━━━━━━━━━━━━• inp.g↓    ║                                                               ║    inn.g↓ •━━━━━━━━━━━━━━━━━━║━━━━━━║━━━━━║━━━━━•     ║     ║
                ║     ║     ║     ║     •━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━• inn.g↓                     inp.g↓ •━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━•     ║     ║     ║     ║
mid             ║     ║     ║     ║     ║   [──•──────────────────────────────║───────────────────────────────────────── vss ─────────────────║──────────────────────────────•──]   ║     ║     ║     ║     ║
                ║     ║     ║     •━━━━━║━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━•━━━━━━━━━━━•                       •━━━━━━━━━━━•━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━║━━━━━•     ║     ║     ║
                ║     ║     ║           ║      ║ tail.sd↑ ━━━━━━━━━━━━━━━━━━━━◆━━━━━━━┿━━━━━━━━━━━┿━━━━━━━━━━━━━━━━━━━━━━━┿━━━━━━━━━━━┿━━━━━━━◆━━━━━━━━━━━━━━━━━━━━ tail.sd↑ ║      ║           ║     ║     ║
                ║     •━━━━━║━━━━━━━━━━━║━━━━━━║━━━━━━━━━━━━•━━━━━━━━━•       ║       │           │                       │           │       ║       •━━━━━━━━━•━━━━━━━━━━━━║━━━━━━║━━━━━━━━━━━║━━━━━•     ║
                ║           ║           ║      ║            │         │       ║       │           │                       │           │       ║       │         │            ║      ║           ║           ║
quad2           ║           ║           ║   [  ║         outp.sd   outp.sd    ║    outn.sd     outn.sd                 outp.sd     outp.sd    ║    outn.sd   outn.sd         ║  ]   ║           ║           ║
                ║           ║           ║   [  ║  vss.g↓                      ║                                                               ║                              ║  ]   ║           ║           ║
                ║           ║           •━━━━━━║━━━━━━━━━━━━━━━━━━• inn.g↓    ║                                                               ║    inp.g↓ •━━━━━━━━━━━━━━━━━━║━━━━━━•           ║           ║
                ║           •━━━━━━━━━━━║━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━• inp.g↓                     inn.g↓ •━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━║━━━━━━━━━━━•           ║
lower           ║           ║           ║   [──•──────────────────────────────║───────────────────────────────────────── vss ─────────────────║──────────────────────────────•──]   ║           ║           ║
                ║           •━━━━━━━━━━━║━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━• inp.g↑     inn.g↑ •━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━║━━━━━━━━━━━•           ║
replica         ║                       ║      ║                              ║     [   vss.g↑                                          ]     ║                              ║      ║                       ║
drains          ║                       ║      ║                              ║          ibias.sd↓ ━━━━━━━━━━━•━━━━━━━━━━━ ibias.sd↓          ║                              ║      ║                       ║
                ║                       ║      ║                              ║                                                               ║                              ║      ║                       ║
                ║                       ║      ║                              ║    ref.sd↓ ━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━ ref.sd↓    ║                              ║      ║                       ║
                ║                       ║      •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━• vss.sd↑ ━━━━━━━━━━━━━━┿━━━━━━━━━━━━━━ vss.sd↑ •━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•      ║                       ║
                ║                       ║      ║                              ║                               │                               ║                              ║      ║                       ║
reference       ║                       ║      ║                              ║       [                    ref.sd                     ]       ║                              ║      ║                       ║
                ║                       ║      ║                              ║                      ibias.g↓ •                               ║                              ║      ║                       ║
bias            ║                       ║   [──•──────────────────────────────║───────────────────────────────║───────── vss ─────────────────║──────────────────────────────•──]   ║                       ║
                ║                       ║      ║            tail.sd↑ ━━━━━━━━━◆━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━◆━━━━━━━━━ tail.sd↑            ║      ║                       ║
tail1           ║                       ║    [ ║      vss.sd↑                 ║                               ║                               ║                              ║ ]    ║                       ║
                ║                       ║      ║                              ║                      ibias.g↓ •                               ║                              ║      ║                       ║
tails           ║                       ║   [──•──────────────────────────────║───────────────────────────────║───────── vss ─────────────────║──────────────────────────────•──]   ║                       ║
                ║                       ║      ║                              ║                      ibias.g↑ •                               ║                              ║      ║                       ║
tail2           ║                       ║    [ ║      vss.sd↓                 ║                               ║                               ║                              ║ ]    ║                       ║
                ║                       ║      ║            tail.sd↓ ━━━━━━━━━◆━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━◆━━━━━━━━━ tail.sd↓            ║      ║                       ║
base            ║                       ║   [──•──────────────────────────────────────────────────────────────║───────── vss ────────────────────────────────────────────────•──]   ║                       ║
                ║                       ║@inn  ║                                                              ║@ibias                                                        ║  @inp║                       ║
bottom          ↓                       ↓      ↓                                                              ↓                                                              ↓      ↓                       ↓
"""

COLUMNS = """
                V     H     E     G     F      S                              A                               X                               B                              U      J     M     I     K     W
drains                                                                                                        •
                                                                                                              ║
                                                                                                              ║
                                                                                                              ║
                                                                                                              ║
                                                                                                              ║
                                                                                                              •
"""

# Over ROUTING and COLUMNS: each load's two landings on its upper
# terminal joined on m2 over its label, which stands between them, so
# that vdd's m2 run goes on unbroken from strap to strap, rather than
# through a landing's cut and the terminal's m1 to the far load. The cell
# is connected without it, through the terminals' m1, and passes LVS.
HEADS = """
                V     H     E     G     F      S                              A                               X                               B                              U      J     M     I     K     W
loads                                                                                               •━━━━•         •━━━━•
"""

SYMMETRY = (
    mirror_x(
        outn="outp",
        inn="inp",
        V="W",
        H="K",
        G="M",
        E="I",
        F="J",
        S="U",
        A="B",
        center="X",
    ),
    half_turn(outn="outp", H="K", G="M", center="X", within=("o3", "o0")),
    half_turn(inn="inp", E="I", F="J", center="X", within=("i3", "i0")),
)

# No other net's metal over the quad's rows and the tap between them than
# theirs (the input pair's precise matching asks for no unrelated metal
# over its gates). `techniques` adds vdd's width, which the parameters
# state.
TECHNIQUES: tuple[Stated, ...] = (clear("quad1", "mid", "quad2"),)


def place_resistor_preamp(layout: Layout) -> NativeRows:
    """The rows that ROUTING routes, as near as the rules let them: their
    gaps are auto, which the lowering widens to the room that the picture
    needs (`Layout.native_rows` gives the rows as drawn)."""
    return layout.place_rows(
        resistors("R1 | R2", name="loads"),
        tap("vss", name="upper"),
        row("M1 M2 | M1 M2", name="quad1", sd="up", dummies=1),
        tap("vss", name="mid"),
        row("M2 M1 | M2 M1", name="quad2", sd="up", dummies=1),
        tap("vss", name="lower"),
        row("M6 | M7", name="replica", sd="down", dummies=1),
        row("M5 | M5", name="reference", sd="up", dummies=1),
        tap("vss", name="bias"),
        row("M0 | M0", name="tail1", sd="up", dummies=1),
        tap("vss", name="tails"),
        row("M0 | M0", name="tail2", sd="down", dummies=1),
        tap("vss", name="base"),
    )


def routing() -> Picture:
    """ROUTING with COLUMNS over it, and HEADS over both, as
    draw_resistor_preamp expands it."""
    return overlay(overlay(parse(ROUTING), parse(COLUMNS)), parse(HEADS))


def drawable(p: ResistorPreampParameters) -> None:
    """Refuse parameters that the picture isn't drawn for, before
    placement: another tail ratio or other finger counts than the parameter
    file's, and fewer than two strips a load. The picture labels each of
    the quad's drains on its own, two a place, which four fingers a place
    give; its tail's columns stand beside the replica and land on the
    tracks of the tail rows' drains, which these counts make wider than the
    replica; it joins the reference's one drain to the middle one of the
    replica's three sources by a stub; and two vias land on each of a
    load's terminals, which one strip's head is too narrow to hold
    (README.md, "Layout")."""
    pair = p.input.fingers * p.input.multiplier
    reference = p.bias.fingers * p.bias.multiplier
    ratio = p.tail_ratio
    counts = {
        "each input transistor": (pair, 16),
        "the reference (M5)": (reference, 2),
        "each replica transistor (M6, M7)": (
            (p.input.fingers // ratio) * p.input.multiplier if ratio > 0 else 0,
            2,
        ),
        "the tail (M0)": (reference * ratio, 16),
    }
    wrong = [
        f"{what} has {got} fingers, the picture {drawn}"
        for what, (got, drawn) in counts.items()
        if got != drawn
    ]
    if ratio != 8:
        wrong.insert(0, f"the tail ratio is {ratio}, the picture's 8")
    if p.load_multiplier < 2:
        wrong.append(
            f"each load has {p.load_multiplier} strip, the picture two or more"
        )
    if wrong:
        raise LayoutError(
            "the resistor-load preamplifier's picture is drawn for the "
            "parameter file's tail ratio and finger counts, labelling the "
            "quad's drains place by place, and for two strips a load or "
            "more: " + "; ".join(wrong)
        )


def techniques(p: ResistorPreampParameters) -> tuple[Stated, ...]:
    """TECHNIQUES, and the width of vdd's wires from m2 up, which the
    parameters state (`vdd_width`), and without which they are refused,
    before placement: at each layer's least width the run over the loads
    carries 1.08 of SKY130's limit (README.md, "Electromigration"). It
    sizes that run, its joints over the loads' upper terminals (HEADS) and
    the straps; where the run meets a strap, its via2 is the array of cuts
    that the narrower holds, one at 0.3 um. The landings on the terminals
    stay a cut of via1 each."""
    if not p.HasField("vdd_width"):
        raise LayoutError(
            "the resistor-load preamplifier's parameters give no vdd_width, "
            "the width of vdd's wires from m2 up, which carry the loads' "
            "current from a strap: each layer's least width is too narrow for "
            'it (README.md, "Electromigration")'
        )
    nm = units.length_nm(p.vdd_width)
    if nm <= 0:
        raise LayoutError(f"vdd_width is {nm} nm; a width is more than 0")
    return (*TECHNIQUES, width("vdd", nm))


def draw_resistor_preamp(p: ResistorPreampParameters, layout: Layout) -> Drawn:
    """Place the rows (`place_resistor_preamp`) and route them from the
    picture, for the finger counts that it is drawn for (`drawable`), vdd's
    wires as wide as the parameters state (`techniques`)."""
    drawable(p)
    stated = techniques(p)
    native = place_resistor_preamp(layout)
    expansion = expand(
        routing(),
        native,
        name="resistor_preamp",
        symmetry=SYMMETRY,
        techniques=stated,
    )
    return draw(layout, expansion, native)


@layout(schematic=resistor_preamp)
def resistor_preamp_layout(p: ResistorPreampParameters, layout: Layout) -> None:
    """The quad and the bias rows in mirror image about a vertical axis, the
    loads on the axis above them, routed from the picture."""
    draw_resistor_preamp(p, layout)
