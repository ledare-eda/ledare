"""The OTA's routing, drawn, with each of its three outputs as an overlay.

Collectors on the pair's and the load's drains rise on m3 at their inner
contacts; the x side's m2 continues to the load's gate (the diode), and the
out side is its mirror image. The tails meet on an m3 column on the axis, and
the inputs leave their gates on short m2 stubs. No net but a row's own is
drawn within the load's or the pair's brackets, which the picture states
(`TECHNIQUES`), for expand to check against it and finish against the drawn
cell.

The output is the out side's m3 trunk (OUTPUT_TRUNK); or an m3 branch from
the trunk's foot on the pair's line (OUTPUT_BRANCH); or that branch lifted to
m4 (OUTPUT_M4), whose lift stands where the pair's out label is: over the m2
collector it would join it.
"""

from __future__ import annotations

from typing import Literal

from ic.ledare.layout.routing.pictures import (
    Picture,
    PictureError,
    clear,
    mirror_x,
    overlay,
    parse,
)

Output = Literal["trunk", "branch", "m4"]

ROUTING = """
                           X          T          O
vdd    [──────────────────────────── vdd ─────────────────────────────]
load   [  vdd.sd↑ @vdd                                                ]  # M3 | M4
       [    x.sd↑ ━━━━━━━━━•                     •━━━━━━━━━ out.sd↑   ]
       [                   ║         x.g         ║                    ]
                           ║          │          ║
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

OUTPUT_TRUNK = """
                                                 O
load
                                                 •
                                                 ║
                                                 ║@out
"""

OUTPUT_BRANCH = """
                                                 O
pair                                             •═══@out
"""

OUTPUT_M4 = """
                                                 O
pair                                             •═══════════•┅┅@out
"""

SYMMETRY = mirror_x(x="out", inp="inn", X="O")

# The matched pairs' rows, each kept clear of other nets' metal, as the
# low-offset OTA's quads are kept clear of other nets' columns
# (`pair_columns`, `load_columns`); each output's overlay keeps them so.
# The block's default layout (ota_layout.py) doesn't: its pins, columns over
# the cell's height, cross both rows.
TECHNIQUES = (clear("load"), clear("pair"))


def routing(output: Output = "trunk") -> Picture:
    """The OTA's picture with its output drawn as ``output`` says."""
    if output not in ("trunk", "branch", "m4"):
        raise PictureError(f"unknown OTA output {output!r}")
    # A conditional, not a lookup, so that the formatter finds the overlays.
    drawn = (
        OUTPUT_TRUNK
        if output == "trunk"
        else OUTPUT_BRANCH
        if output == "branch"
        else OUTPUT_M4
    )
    return overlay(parse(ROUTING), parse(drawn, horizontal="m4", vertical="m3"))
