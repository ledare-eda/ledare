"""The mirror bank's routing, drawn: the same construction as draw_bank.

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
from ic.blocks.mirror_bank.mirror_bank_layout import place_bank
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParams
from ic.ledare.layout.layout import Layout, LayoutError, layout
from ic.ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    draw,
    expand,
    half_turn,
    mirror_x,
    mirror_y,
    parse,
    shield,
)

ROUTING = """
                        W P X                       Y Q Z                S  I  T  V  C  D
tap3 [ ───────────────────────────── vss ────────────────────────────•]━━•━━━━━•━━•
                               ibias.g↑ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║
r5   [  vss.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•]━━║━━║━━║━━•  # M4 M4 M4 | M4 M4 M4
        outd.sd↓ ━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━ outd.sd↓ •━━║━━║━━║━━║━━━━━•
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
        outd.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━ outd.sd↑ •━━║━━║━━║━━║━━━━━•
r0   [  vss.sd↓ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•]━━║━━║━━║━━•  # M4 M4 M4 | M4 M4 M4
                               ibias.g↓ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━•  ║  ║@
tap0 [ ───────────────────────────── vss ────────────────────────────•]━━•━━━━━•━━•
"""

SYMMETRY = (
    # The middle rows' collectors are each other's images.
    mirror_y(r2="r3", within=("r3", "r2")),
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

# The automatic layout's `ibias_shield`: ibias's column between grounded ones.
TECHNIQUES = (shield("ibias", by="vss"),)


def routing() -> Picture:
    """The bank's picture, as draw_bank_picture expands it."""
    return parse(ROUTING)


def draw_bank_picture(p: MirrorBankParams, layout: Layout) -> Drawn:
    if not p.ibias_shield:
        raise LayoutError("the drawn bank shields ibias; draw the unshielded bank too")
    native, _ = place_bank(p, layout)
    expansion = expand(
        routing(), native, name="bank", symmetry=SYMMETRY, techniques=TECHNIQUES
    )
    return draw(layout, expansion, native)


@layout(schematic=mirror_bank)
def mirror_bank_picture_layout(p: MirrorBankParams, layout: Layout) -> None:
    """The authored bank, routed from its picture."""
    draw_bank_picture(p, layout)
