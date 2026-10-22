"""The OTA's routing, drawn: the same construction as the trunk output.

Collectors on the pair's and the load's drains rise on m3 at their inner
contacts; the x side's m2 continues to the load's gate (the diode), and the
out side is its mirror image. The tails meet on an m3 column on the axis, and
the inputs leave their gates on short m2 stubs.
"""

from __future__ import annotations

from collections.abc import Sequence

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_pb2 import OtaParams
from ic.blocks.ota.ota_routing_layout import DEFAULT_GAPS_NM, place_ota
from ic.ledare.layout.layout import Layout, layout
from ic.ledare.layout.routing.pictures import Drawn, draw, expand, mirror_x, parse

ROUTING = """
                           X          T          O
vdd    [──────────────────────────── vdd ─────────────────────────────]
load   [ vdd.sd ↑ @vdd                                                ]  # M3 | M4
       [   x.sd ↑ ━━━━━━━━━•                     •━━━━━━━━━ out.sd ↑  ]
       [                   ║         x.g         ║                    ]
                           ║          │          ║@out
pair   [   x.sd ↑ ━━━━━━━━━•━━━━━━━━━━•          •━━━━━━━━━ out.sd ↑  ]  # M1 | M2
       [                                                              ]
       [ tail.sd ↑ ━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━ tail.sd ↑  ]
       [                 inp.g        ║        inn.g                  ]
                           │          ║          │
             @inp ━━━━━━━━━•          ║          •━━━━━━━━━ @inn
                                      ║
bias   [ ibias.sd+g @ibias            ║                               ]  # M5 M6 | M6 M5
       [ tail.sd ↓ ━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━ tail.sd ↓  ]
       [ vss.sd ↓ @vss                                                ]
vss    [──────────────────────────── vss ─────────────────────────────]
"""

SYMMETRY = mirror_x(x="out", inp="inn", X="O")


def draw_ota_picture(layout: Layout, *, gaps: Sequence[int] = DEFAULT_GAPS_NM) -> Drawn:
    native = place_ota(layout, gaps=gaps)
    expansion = expand(parse(ROUTING), native, name="ota", symmetry=[SYMMETRY])
    return draw(layout, expansion, native)


@layout(schematic=ota)
def ota_picture_layout(p: OtaParams, layout: Layout) -> None:
    """The trunk-output OTA, routed from its picture."""
    draw_ota_picture(layout, gaps=p.routing_gaps_nm or DEFAULT_GAPS_NM)
