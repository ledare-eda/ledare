"""The preamplifier's layout: its rows, placed natively (`place_preamp`),
routed from a picture, ROUTING, with the inputs' columns drawn over it,
COLUMNS.

The rows, top to bottom: the supply's tap; the loads, `M3 | M4`, in its
well; the input pair as a cross-coupled quad, `M1 M2 | M1 M2` over `M2 M1 |
M2 M1`, so that M1 and M2 each have a quarter of their fingers in each of
four places whose centroid is the middle of the quad; the tail and the
bias diode, `M5 M0 | M0 M5`, the tail's halves sharing their source on the
axis; and the ground's tap. The right half of each row is the left one's
mirror image, and so is the routing, but for where the pairs cross.

Each side has a column for each output and each input: on the left, D
(outp) and F (outn), E (inp) and G (inn). They join the quad's drains and
gates in the channels between its rows and beside them, and the outputs
the loads' gates, each load a diode (`outn.sd+g`). E and G stand on the
upper row's gates, over both rows' drains on the same x, and G over the
lower row's gate there too, so COLUMNS draws them over ROUTING from the
lower row's gates up (pictures.md, "A run over what it doesn't join"). D
and V, the outputs' columns that end at their crossing, stand outside the
quad's brackets, beside its rows, so that no other net's m3 covers its
gates but the edges of F's and R's (README.md, "Matching").

Above the supply's tap the sides' columns cross the axis, each pair on four
`m2` tracks (decisions/authored_routing.md, "Nets that cross the axis cross
on four m2 tracks"), the outputs on o3 to o0, next to the tap's rail, and the inputs
above them on i3 to i0: outn rises from F on the lowest of its four, o0,
steps up just left of the axis and crosses it on o1, the third from the
top, to V; outp does the same turned half a turn, from R, on o3 and o2;
each also runs on the other's tracks from its columns towards the axis,
ending at nothing (◦), so that each column meets the tracks that its
image's does. The inputs cross alike, inn from G and inp from P. The middle tracks and the steps aren't mirror images, so
the pair next to the rail couples to it unalike, by about 9 aF in either
order; the symmetry test's tolerance, 1 % of the larger capacitance, rates
it lower for the outputs, whose capacitances to vdd are five times the
inputs', so they cross next to the rail (README.md, "Layout").

Every port's pin is a strap over the cell's height (↕), one column per
net: F, G, P and R, the left one of outn and inn and the right one of outp
and inp, mirror images; ibias's on the axis, X; and the supplies' a column
each side, B and Y for vss, C and W for vdd, landing on their rails,
vss's between the tail row's straps and vdd's beyond the loads'. The
tail's columns, A and Z, join the quad's sources, collected above each of
its rows, and land (◆) on the track below the tail row that collects the
tail's drains, wherever they stand along it. The bias diode's drains
collect on a track below that one, which rises to ibias's pin on the
axis.
"""

from __future__ import annotations

from ic.blocks.preamp.preamp import preamp
from ic.blocks.preamp.preamp_pb2 import PreampParameters
from ic.ledare.layout.layout import (
    Gap,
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
    draw,
    expand,
    half_turn,
    mirror_x,
    overlay,
    parse,
)

# The tail's drains collect on one track below its row, which A and Z land
# on (◆) where they stand, between its first and second drains and its
# fifth and sixth at the parameter file's sizes, taking no contact
# (pictures.md, "Landings on a track"). The bias diode's two drains collect
# on a track of their own below, which rises to X: strapped to their gate
# as the circuit's diode reads, `ibias.sd+g`, they can't be drawn beside the
# access of that gate on X, whose via's m1 the lowering's proof needs apart
# from the m1 bus that joins the straps to the gate, which no order of the
# picture's can give (gap 18).
ROUTING = """
                  A         B      C            D          E           F         G           X           P         R           U          V            W      Y         Z
top                         ↑      ↑                                   ↑         ↑           ↑           ↑         ↑                                   ↑      ↑
                            ║@vss↕ ║@vdd↕                              ║@outn↕   ║@inn↕      ║      @inp↕║   @outp↕║                              @vdd↕║ @vss↕║
i3                          ║      ║                                   ║         •━━━━━━━━◦  ║  ┏━━━━━━━━•         ║                                   ║      ║
                            ║      ║                                   ║         ║           ║  ┃        ║         ║                                   ║      ║
i2                          ║      ║                       •━━━━━━━━━━━║━━━━━━━━━║━━━━━━━━━━━║━━┛  ◦━━━━━║━━━━━━━━━║━━━━━━━━━━━•                       ║      ║
                            ║      ║                       ║           ║         ║           ║           ║         ║           ║                       ║      ║
i1                          ║      ║                       •━━━━━━━━━━━║━━━━━━━━━║━━━━━◦  ┏━━║━━━━━━━━━━━║━━━━━━━━━║━━━━━━━━━━━•                       ║      ║
                            ║      ║                                   ║         ║        ┃  ║           ║         ║                                   ║      ║
i0                          ║      ║                                   ║         •━━━━━━━━┛  ║  ◦━━━━━━━━•         ║                                   ║      ║
o3                          ║      ║                                   •━━━━━━━━━━━━━━━━━━◦  ║  ┏━━━━━━━━━━━━━━━━━━•                                   ║      ║
                            ║      ║                                   ║                     ║  ┃                  ║                                   ║      ║
o2                          ║      ║            •━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━║━━┛  ◦━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━•            ║      ║
                            ║      ║            ║                      ║                     ║                     ║                      ║            ║      ║
o1                          ║      ║            •━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━◦  ┏━━║━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━•            ║      ║
                            ║      ║            ║                      ║                  ┃  ║                     ║                      ║            ║      ║
o0                          ║      ║            ║                      •━━━━━━━━━━━━━━━━━━┛  ║  ◦━━━━━━━━━━━━━━━━━━•                      ║            ║      ║
vdd     [───────────────────║──────•────────────║──────────────────────║─────────────────────║──── vdd ────────────║──────────────────────║────────────•──────║───────────────────]
load                        ║      ║            ║                      ║    [       vdd.sd↑  ║                ]    ║                      ║            ║      ║  # M3 | M4
                            ║      ║            ║                      ║    [      outn.sd+g ║ outp.sd+g      ]    ║                      ║            ║      ║
                            ║      ║            ║ outn.sd↑ •━━━━━━━━━━━•━━━━━━━━━━━• outn.g↓ ║ outp.g↓ •━━━━━━━━━━━•━━━━━━━━━━━• outp.sd↑ ║            ║      ║
                            ║      ║            •━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━• outp.sd↑  ║  outn.sd↑ •━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━•            ║      ║
                  •━━━━━━━━━║━━━━━━║━• tail.sd↑━║━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━║━tail.sd↑ •━║━━━━━━║━━━━━━━━━•
quad1             ║         ║      ║            ║  [                   ║                     ║                     ║                   ]  ║            ║      ║         ║  # M1 M2 | M1 M2
                  ║         ║      ║            ║   inp.g↓ •           ║  inn.g↓ •           ║           • inp.g↓  ║           • inn.g↓   ║            ║      ║         ║
                  ║         ║      ║            ║                      ║                     ║                     ║                      ║            ║      ║         ║
                  ║         ║      ║            •━━━━━━━━━━• outp.sd↑  •━━━━━━━━━• outn.sd↑  ║  outp.sd↑ •━━━━━━━━━•  outn.sd↑ •━━━━━━━━━━•            ║      ║         ║
                  •━━━━━━━━━║━━━━━━║━• tail.sd↑━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━tail.sd↑ •━║━━━━━━║━━━━━━━━━•
quad2             ║         ║      ║               [                   ║                     ║                     ║                   ]               ║      ║         ║  # M2 M1 | M2 M1
                  ║         ║      ║                       •━━━━━━━━━━━║━━━━━━━━━• inp.g↓    ║    inn.g↓ •━━━━━━━━━║━━━━━━━━━━━•                       ║      ║         ║
                  ║         ║      ║                                   ║                     ║                     ║                                   ║      ║         ║
                  ║         ║      ║                inn.g↓ •━━━━━━━━━━━║━━━━━━━━━•  ibias.g↑ •           •━━━━━━━━━║━━━━━━━━━━━• inp.g↓                ║      ║         ║
tail    [         ║         ║      ║  vss.sd↓                          ║         ║           ║           ║         ║                                   ║      ║         ║         ]  # M5 M0 | M0 M5
         tail.sd↓━◆━━━━━━━━━║━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━║━━━━━━━━━━━║━━━━━━━━━━━║━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━║━━━━━━━━━◆━tail.sd↓
          ibias.sd↓ ━━━━━━━━║━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━║━━━━━━━━━━━•━━━━━━━━━━━║━━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━║━━━━━━━━ ibias.sd↓  # not ibias.sd+g: gap 18
vss     [───────────────────•──────║───────────────────────────────────║─────────║─── vss ───║───────────║─────────║───────────────────────────────────║──────•───────────────────]
                            ║      ║                                   ║         ║           ║@ibias↕    ║         ║                                   ║      ║
bottom                      ↓      ↓                                   ↓         ↓           ↓           ↓         ↓                                   ↓      ↓
"""

# The inputs' columns where they pass over other nets' vias on their x,
# each from its lowest via to its first on its crossing: E and U from
# their joins with the lower row's gates, over its drains and the upper
# row's, standing on the upper row's gates on the way; G and P from their
# joins with the lower row's gates, over the gate on their x and both
# rows' drains. A via at each join stacks on ROUTING's there. The lines
# follow on from i1.
COLUMNS = """
                  A         B      C            D          E           F         G           X           P         R           U          V            W      Y         Z
i1                                                         •                                                                   •
                                                           ║                                                                   ║
                                                           ║                     •                       •                     ║
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           •                     •                       •                     •
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           ║                     ║                       ║                     ║
                                                           •                     ║                       ║                     •
                                                                                 ║                       ║
                                                                                 •                       •
"""

# The two sides are mirror images, and each crossing is its own image
# turned half a turn about the middle of its four tracks.
SYMMETRY = (
    mirror_x(outn="outp", inn="inp", A="Z", B="Y", C="W", D="V", E="U", F="R", G="P"),
    half_turn(outn="outp", F="R", D="V", center="X", within=("o3", "o0")),
    half_turn(inn="inp", G="P", E="U", center="X", within=("i3", "i0")),
)

# The gaps between the rows' envelopes, top to bottom, each the least that
# the picture draws in, which the lowering derives (auto): between the
# supply's tap and the loads, whose sources strap up to its rail, what the
# rules ask (160 nm on gf180mcuD); between the loads and the quad, the
# outputs' two tracks and the upper row's tail (1105); between the quad's
# rows, the upper row's gates and the lower row's drains and tail (1100);
# between the quad and the tail, the lower row's gates and the tail's
# (810); between the tail and the ground's tap, the tail's track and the
# bias diode's (1055). The loads and the quad are placed at least 590 nm
# apart, which the lowering widens to 1105: as placed, the loads'
# n-well then stands 1 um or more from the upper row's n-diffusion, so that
# its tap distance from the ground's tap, which the lowering keeps as it
# widens the gaps, is DF.14's 20 um rather than LU.4's 15 um, which the rows
# can't keep since the matched transistors' contacts are enclosed by 0.12 um
# of m1 on every side (CO.6iii, step 8c of proposals/done/signoff.md), each
# matched row 0.165 um taller; at 580 nm it is still 15 um (decisions/
# blocks.md, the preamplifier's placement). The bound works around the
# lowering's reading the tap distance as the rows are placed, not as it
# widens them (decisions/rows.md, "As a lowering spreads the rows, ...";
# proposals/framework_feedback.md, "The tap distance that a lowering keeps
# is the rule at the rows' placed space"): it goes once the lowering
# re-reads it.
_GAPS: dict[str, tuple[Gap, ...]] = {
    "gf180mcuD": (auto, at_least(590), auto, auto, auto)
}


def place_preamp(layout: Layout) -> NativeRows:
    """The rows that ROUTING routes, with their gaps, as near as the rules
    let them until the lowering places them again where the routing needs
    room (`Layout.native_rows`)."""
    gaps = _GAPS.get(layout.pdk.name)
    if gaps is None:
        raise LayoutError(f"the preamplifier has no gaps for {layout.pdk.name}")
    return layout.place_rows(
        tap("vdd", name="vdd"),
        row("M3 | M4", name="load", sd="up"),
        row("M1 M2 | M1 M2", name="quad1", sd="up"),
        row("M2 M1 | M2 M1", name="quad2", sd="up"),
        row("M5 M0 | M0 M5", name="tail", sd="down"),
        tap("vss", name="vss"),
        gaps=gaps,
    )


def routing() -> Picture:
    """ROUTING with COLUMNS over it, as draw_preamp expands it."""
    return overlay(parse(ROUTING), parse(COLUMNS))


def drawable(p: PreampParameters) -> None:
    """Refuse other finger counts of the pair than the parameter file's,
    before placement: the picture accesses each place's drain of the quad
    on its own, which two fingers a place give. The tail's track collects
    any number of drains."""
    pair = p.input.fingers * p.input.multiplier
    if pair != 8:
        raise LayoutError(
            "the preamplifier's picture is drawn for 8 fingers of each input "
            f"transistor, two a place of the quad; the parameters give {pair}"
        )


def draw_preamp(p: PreampParameters, layout: Layout) -> Drawn:
    """Place the rows (`place_preamp`) and route them from the picture, for
    the finger counts that it is drawn for (`drawable`)."""
    drawable(p)
    native = place_preamp(layout)
    expansion = expand(routing(), native, name="preamp", symmetry=SYMMETRY)
    return draw(layout, expansion, native)


@layout(schematic=preamp)
def preamp_layout(p: PreampParameters, layout: Layout) -> None:
    """The quad and its loads in mirror image about a vertical axis, the
    tail below them, routed from the picture."""
    draw_preamp(p, layout)
