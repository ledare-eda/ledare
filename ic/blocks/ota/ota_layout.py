"""Layout generator for the five-transistor OTA, routed from its picture."""

from __future__ import annotations

from collections.abc import Sequence

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_pb2 import OtaParameters
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    columns_from_proto,
    layout,
    row,
    tap,
)
from ic.ledare.layout.routing.pictures import clear, draw, expand, mirror_x, parse

# Collectors on the pair's and the load's drains rise on m3 at their inner
# contacts. The x side's m2 continues to the load's gate (the diode), and the
# out side is its mirror image, whose m3 trunk between the load and the pair
# is the output's pin. The tails meet on an m3 column on the axis, and the
# inputs leave their gates on short m2 stubs.
ROUTING = """
                           X          T          O
vdd    [──────────────────────────── vdd ─────────────────────────────]
load   [  vdd.sd↑ @vdd                                                ]  # M3 | M4
       [    x.sd↑ ━━━━━━━━━•                     •━━━━━━━━━ out.sd↑   ]
       [                   ║         x.g         ║                    ]
                           ║          │          ║@out
pair   [    x.sd↑ ━━━━━━━━━•━━━━━━━━━━•          •━━━━━━━━━ out.sd↑   ]  # M1 | M2
       [                                                              ]
       [  tail.sd↑ ━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━ tail.sd↑   ]
       [                 inp.g        ║        inn.g                  ]
                           │          ║          │
             @inp ━━━━━━━━━•          ║          •━━━━━━━━━ @inn
                                      ║
bias   [ ibias.sd+g @ibias            ║                               ]  # M5 M6 | M6 M5
       [  tail.sd↓ ━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━ tail.sd↓   ]
       [  vss.sd↓ @vss                                                ]
vss    [──────────────────────────── vss ─────────────────────────────]
"""

SYMMETRY = mirror_x(x="out", inp="inn", X="O")

# The matched pairs' rows, each kept clear of other nets' metal, which
# finish checks in the drawn cell.
TECHNIQUES = (clear("load"), clear("pair"))

# Minimum gaps between the rows' envelopes, top to bottom: vdd/load,
# load/pair, pair/bias, bias/vss (README.md, "Layout").
GAPS_NM = (600, 1000, 1200, 600)


def place_ota(layout: Layout, gaps: Sequence[int] = GAPS_NM) -> NativeRows:
    """Place the rows that ROUTING routes, `gaps` apart."""
    return layout.place_rows(
        tap("vdd", name="vdd"),
        row("M3 | M4", name="load", sd="up"),
        row("M1 | M2", name="pair", sd="up"),
        row("M5 M6 | M6 M5", name="bias", sd="down"),
        tap("vss", name="vss"),
        gaps=gaps,
    )


@layout(schematic=ota)
def ota_layout(p: OtaParameters, layout: Layout) -> None:
    """The input pair and the load, the schematic's mirrored pairs, in
    mirror image about a vertical axis, the load above the pair in the
    well of the supply's tap, and below the pair the tail and the bias
    transistor, centred on the axis, the bias transistor's halves sharing
    their drain on it; routed from ROUTING, with `routing_gaps_nm` between
    the rows if the parameters set it.

    The picture keeps the pair's and the load's rows clear of other nets'
    metal (`TECHNIQUES`). `pair_columns` and `load_columns` are the
    low-offset OTA's quads' groups (see README.md, "Keeping columns off
    the quads"), which this layout doesn't read, so it refuses them set
    to CLEAR rather than ignore them.
    """
    for name, value in (
        ("pair_columns", p.pair_columns),
        ("load_columns", p.load_columns),
    ):
        if value and columns_from_proto(value) != "any":
            raise LayoutError(
                f"{name} is {columns_from_proto(value).upper()}, which only "
                "the low-offset OTA's layout reads, for its quads' groups: "
                "this layout's picture keeps its pair and load clear of "
                "other nets' metal as it is; leave it unset, or ANY"
            )
    native = place_ota(layout, p.routing_gaps_nm or GAPS_NM)
    expansion = expand(
        parse(ROUTING),
        native,
        name="ota",
        symmetry=[SYMMETRY],
        techniques=TECHNIQUES,
    )
    draw(layout, expansion, native)
