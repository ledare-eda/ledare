"""The mirror bank's layout: six common-centroid rows, routed from their picture.

Every row collects its gate, sources and outputs on m2 and feeds them right to
six m3 columns outside the rows: ibias (I) between two grounded shields (S, T),
vss (V), outc (C) and outd (D). Facing rows join their sources on m1. Between
the middle rows, outa and outb cross with equal lengths and vias: the accesses
mirror each other, the lower ones turn half about their own column, and the
two crossing tracks turn half about the block's centre.

The picture states the shield (`TECHNIQUES`), which expand checks against the
picture and finish against the drawn cell: S and T are the nearest m3 on
either side of I along each of its lines, and they land on the tap rails.
"""

from __future__ import annotations

from ic.blocks.mirror_bank.mirror_bank import mirror_bank
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParameters
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    layout,
    row,
    tap,
)
from ic.ledare.layout.routing.pictures import (
    Drawn,
    draw,
    expand,
    half_turn,
    least_spaces,
    mirror_x,
    mirror_y,
    parse,
    shield,
    spacing,
)

ROUTING = """
                        W P X                       Y Q Z                S  I  T  V  C  D
tap3 [ ───────────────────────────── vss ────────────────────────────•]━━•━━━━━•━━•
                               ibias.g↑ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║
r5   [  vss.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•]━━║━━║━━║━━•  # M4 M4 M4 | M4 M4 M4
        outd.sd↓ ━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━ outd.sd↓ •━━━━║━━║━━║━━║━━━━━•
       vss.sd↕                          │                                ║  ║  ║  ║     ║
        outc.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━┿━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━║━━║━━║━━║━━•  ║
r4   [  vss.sd↓ ━━━━━━━━━━━━━━━━━━━━━━━━┿━━━━━━━━━━━━━━━━━━━━━━━━━━━━•]━━║━━║━━║━━•  ║  ║  # M3 M3 M4 | M4 M3 M3
     [                               outd.sd                          ]  ║  ║  ║  ║  ║  ║
                               ibias.g↓ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║  ║  ║
tap2 [ ───────────────────────────── vss ────────────────────────────•]━━•━━║━━•━━•  ║  ║
                               ibias.g↑ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║  ║  ║
r3   [  vss.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•]━━║━━║━━║━━•  ║  ║  # M1 M1 M0 | M0 M2 M2
     [                        ibias.sd↑ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━]━━║━━•  ║  ║  ║  ║
     [                 outa.sd                     outb.sd            ]  ║  ║  ║  ║  ║  ║
     [                    │                           │               ]  ║  ║  ║  ║  ║  ║
     [                    •━•                       •━•               ]  ║  ║  ║  ║  ║  ║
       ibias.sd↕            ║                       ║                    ║  ║  ║  ║  ║  ║
                        •━━━║━━━━━━━━━━━━━@outb━━━━━•                    ║  ║  ║  ║  ║  ║
       vss.sd↕          ║   ║                                            ║  ║  ║  ║  ║  ║
                        ║   •━━━━━━━━━━━━━@outa━━━━━━━━━•                ║  ║  ║  ║  ║  ║
                        ║                               ║                ║  ║  ║  ║  ║  ║
r2   [                  •━•                           •━•             ]  ║  ║  ║  ║  ║  ║  # M2 M2 M0 | M0 M1 M1
     [                    │                           │               ]  ║  ║  ║  ║  ║  ║
     [                 outb.sd                     outa.sd            ]  ║  ║  ║  ║  ║  ║
     [                        ibias.sd↓ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━]━━║━━•  ║  ║  ║  ║
     [  vss.sd↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•]━━║━━║━━║━━•  ║  ║
                               ibias.g↓ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║  ║  ║
tap1 [ ───────────────────────────── vss ────────────────────────────•]━━•━━║━━•━━•  ║@ ║@
                               ibias.g↑ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║  ║  ║
r1   [                               outd.sd                          ]  ║  ║  ║  ║  ║  ║  # M3 M3 M4 | M4 M3 M3
     [  vss.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━━┿━━━━━━━━━━━━━━━━━━━━━━━━━━━━•]━━║━━║━━║━━•  ║  ║
        outc.sd↓ ━━━━━━━━━━━━━━━━━━━━━━━┿━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━║━━║━━║━━║━━•  ║
       vss.sd↕                          │                                ║  ║@ ║  ║     ║
        outd.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━ outd.sd↑ •━━━━║━━║━━║━━║━━━━━•
r0   [  vss.sd↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•]━━║━━║━━║━━•  # M4 M4 M4 | M4 M4 M4
                               ibias.g↓ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║@
tap0 [ ───────────────────────────── vss ────────────────────────────•]━━•━━━━━•━━•
"""

SYMMETRY = (
    # The array is its own image top to bottom: its rows and tap rows are
    # each other's, the middle rows' collectors too, so that the gaps that
    # the lowering derives (auto) keep every row's image as far from the
    # middle as the row, and the members' centroids together.
    mirror_y(r0="r5", r1="r4", r2="r3", tap0="tap3", tap1="tap2"),
    # The crossing's accesses mirror each other across the axis...
    mirror_x(outa="outb", P="Q", X="Y", W="Z", within=("r3", "r2")),
    # ...the lower ones turn half about their own column...
    half_turn(
        outa="outb", center="P", within=("r3", "r2"), about=("r3.outa.sd", "r2.outb.sd")
    ),
    # ...and the crossing tracks turn half about the block's centre.
    half_turn(
        outa="outb",
        W="Z",
        X="Y",
        within=("r3", "r2"),
        about=("r3.outa.sd", "r2.outa.sd"),
    ),
)

# ibias's column between grounded ones. It buys the bank little, but the bank
# is the block that exercises a picture's shield (README.md, "The shield").
TECHNIQUES = (shield("ibias", by="vss"),)

# On gf180mcuD the rows' m2 tracks at G13's relaxed space would stand the
# matched groups' rows 5.17 um apart, past the 5 um that their compactness
# allows (README.md, "Matching"): they keep the least space.
_LEAST_SPACES = {
    "gf180mcuD": (
        least_spaces(
            layers="m2",
            why=(
                "the rows' m2 tracks at the relaxed space would stand the "
                "matched groups' rows 5.17 um apart, past the 5 um that their "
                "compactness allows"
            ),
        ),
    )
}

# On both PDKs ibias's metal twice the least spacing from the outputs':
# where the lowering stands ibias's vias as its solve chooses, the outputs
# couple to ibias unalike, their difference over the spec's limit; kept so,
# they stand alike (README.md, "The shield").
_SPACINGS = {
    pdk: (spacing("ibias", ("outa", "outb"), times=2),)
    for pdk in ("gf180mcuD", "sky130A")
}

# The array's rows from the top, a name a finger: the reference M0 in the
# middle, the unit outputs M1 and M2 beside it, crossed, and M3 and M4
# around them, so that every transistor's centroid is the array's middle.
_ARRAY = (
    "M4 M4 M4 | M4 M4 M4",
    "M3 M3 M4 | M4 M3 M3",
    "M1 M1 M0 | M0 M2 M2",
    "M2 M2 M0 | M0 M1 M1",
    "M3 M3 M4 | M4 M3 M3",
    "M4 M4 M4 | M4 M4 M4",
)


# The rows of contacts of the middle tap rows, tap1 and tap2, each other's
# images, by PDK, else one: on sky130A two, as one row in every tap held
# 2.94 % of the channels' area, short of Ledare's rough estimate of more
# than 3 % (GF180MCU's LU.7), where two hold 4.40 %, the cell 0.02 um
# taller (README.md, "The layout drawn").
_MIDDLE_CONTACT_ROWS = {"sky130A": 2}


def place_bank(p: MirrorBankParameters, layout: Layout) -> NativeRows:
    """Place the six rows, a dummy at each end of each, between four tap
    rows, each pair of rows facing each other, as near as the rules let
    them: their gaps are auto, which the lowering widens to the room that
    the picture needs, the gates' channels between a row and its tap row
    and the drains' between a pair's rows (`Layout.native_rows` gives the
    rows as drawn)."""
    # The picture names one contact of each net a place, which the rows give
    # with one finger a place: the reference's four.
    if p.unit.fingers * p.unit.multiplier * p.reference_units != 4:
        raise LayoutError(
            "the bank's picture is drawn for four reference fingers, one per place"
        )
    # From the top, r5 to r0: the upper row of each pair with its sources
    # and drains down, the lower one up, so that the two face each other.
    rows = [
        row(names, name=f"r{5 - k}", sd="down" if k % 2 == 0 else "up", dummies=1)
        for k, names in enumerate(_ARRAY)
    ]
    middle = _MIDDLE_CONTACT_ROWS.get(layout.pdk.name, 1)
    taps = [
        tap("vss", name=f"tap{i}", contact_rows=middle if i in (1, 2) else 1)
        for i in (3, 2, 1, 0)
    ]
    return layout.place_rows(
        taps[0], *rows[0:2], taps[1], *rows[2:4], taps[2], *rows[4:6], taps[3]
    )


def draw_bank(p: MirrorBankParameters, layout: Layout) -> Drawn:
    """Place the common-centroid array and route it from its picture; what
    `draw` drew, with the orders that it completed."""
    native = place_bank(p, layout)
    expansion = expand(
        parse(ROUTING),
        native,
        name="bank",
        symmetry=SYMMETRY,
        techniques=(
            *TECHNIQUES,
            *_LEAST_SPACES.get(layout.pdk.name, ()),
            *_SPACINGS.get(layout.pdk.name, ()),
        ),
    )
    return draw(layout, expansion, native)


@layout(schematic=mirror_bank)
def mirror_bank_layout(p: MirrorBankParameters, layout: Layout) -> None:
    """The bank, drawn from its picture (`draw_bank`)."""
    draw_bank(p, layout)
