"""Layout generator for the buck converter's power stage, routed from its
pictures: MP's rows, then MN's row in a guard ring, on gf180mcuD in a
second ring, as GF180MCU's I/O latch-up rules ask of the forward-biased
diffusion that the schematic states."""

from __future__ import annotations

from ic.blocks.buck_stage.buck_stage import buck_stage
from ic.blocks.buck_stage.buck_stage_pb2 import BuckStageParameters
from ic.ledare import units
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    Native,
    NativeRows,
    layout,
    order,
    ring,
    row,
    tap,
)
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Stated,
    draw,
    expand,
    parse,
    stack,
    width,
)

# MP's fingers are in two rows, turned away from the tap of their n-well
# between them, as the power switch's are, with a well tap beyond each:
# each row's sources strap on m1 to the middle tap's rail, vdd, and its
# drains collect on a track between the row and the rail, lx's. vdd's
# column (V) lands on the rail and rises to the top edge as its pin; pg's
# (G) joins the rows' gates and rises too. lx's column (O) lands on both
# tracks between their ends, so that each track's current splits towards
# it, and falls to MN's (MN_RING or MN_SECOND_RING). W joins the well taps
# to the middle rail, on m4 at vdd's width, over lx's tracks.
MP_ROWS = """
                    G           V               O               W
top                 ↑           ↑
                    ║@pg        ║@vdd
vdd_upper [─────────║───────────║────── vdd ────────────────────•─────]
upper     [         •━━━━━━━━━━━║━━━ pg.g↑                      ┇     ]  # MP
          [         ║ vdd.sd↓   ║                               ┇     ]
                    ║ lx.sd↓ ━━━║━━━━━━━━━━━━━━━◆━━━━━━━━━━━━━━━┇━━━ lx.sd↓
mid       [─────────║───────────•────── vdd ────║───────────────•─────]
                    ║ lx.sd↑ ━━━━━━━━━━━━━━━━━━━◆━━━━━━━━━━━━━━━┇━━━ lx.sd↑
lower     [         ║ vdd.sd↑                   ║               ┇     ]  # MP
          [         •━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━ pg.g↓      ┇     ]
vdd_lower [──────────────────────────── vdd ────║───────────────•─────]
"""

# MN's row in a guard ring of the substrate's taps, as its drain is stated
# forward-biased: its sources strap up to the ring's top rail, its drains
# collect on a track between the row and the rail, which O lands on, and
# its gates on one below the row, whose column (H) falls to the bottom
# edge, ng's pin. vss's column (S) lands on the ring's top rail and falls
# to the bottom edge as its pin, and O goes on down as lx's. The drains'
# track stands between MN's diffusion and MP's, which keeps them apart.
MN_RING = """
                        H                       O       S
ringtop   [────────────────────────── vss ──────║───────•─────────────]
                        lx.sd↑ ━━━━━━━━━━━━━━━━━◆━━━━━━━║━━━━━ lx.sd↑
nrow      [                vss.sd↑              ║       ║             ]  # MN
          [             •━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━║━━━ ng.g↓    ]
ringbot   [─────────────║──────────── vss ──────║───────║─────────────]
                        ║@ng                    ║@lx    ║@vss
bottom                  ↓                       ↓       ↓
"""

# MN_RING in a second ring, of n-well taps on vdd in an annulus of n-well,
# which W joins to vdd, as GF180MCU's IO.1 (a2) asks around a forward-
# biased NCOMP. MN's drains' track, between its row and MP's, keeps MP's
# diffusion beyond IO.1 (b)'s 15 um of MN's marked diffusion.
MN_SECOND_RING = """
                        H                       O       S       W
                                                ║               ┇
outer_top [────────────────────────── vdd ──────║───────────────•─────]
ringtop   [────────────────────────── vss ──────║───────•─────────────]
                        lx.sd↑ ━━━━━━━━━━━━━━━━━◆━━━━━━━║━━━━━ lx.sd↑
nrow      [                vss.sd↑              ║       ║             ]  # MN
          [             •━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━║━━━ ng.g↓    ]
ringbot   [─────────────║──────────── vss ──────║───────║─────────────]
outer_bot [─────────────║──────────── vdd ──────║───────║─────────────]
                        ║@ng                    ║@lx    ║@vss
bottom                  ↓                       ↓       ↓
"""


def _nm(p: BuckStageParameters, field: str) -> int | None:
    """A length of the parameters in nm; None where it is unset, for the
    least."""
    if not p.HasField(field):
        return None
    nm = units.length_nm(getattr(p, field))
    if nm <= 0:
        raise LayoutError(f"{field} is {nm} nm; unset, it is the least")
    return nm


def techniques(p: BuckStageParameters) -> tuple[Stated, ...]:
    """The widths of vdd's and vss's wires, and of lx's, on m2 and m3, and
    of vdd's on m4 too, W's, which the parameters state; each layer's
    least where they don't."""
    stated: list[Stated] = []
    supplies = _nm(p, "wire_width")
    if supplies is not None:
        stated.append(width("vdd", supplies, layers=("m2", "m3", "m4")))
        stated.append(width("vss", supplies, layers=("m2", "m3")))
    lx = _nm(p, "lx_width")
    if lx is not None:
        stated.append(width("lx", lx, layers=("m2", "m3")))
    return tuple(stated)


def _mn(p: BuckStageParameters, rail: int | None) -> tuple[Native, ...]:
    """MN's row in its ring, and where the parameters ask, the second ring
    around it."""
    guard = ring(
        tap("vss", name="ringtop", rail_width=rail, contact_rows=4),
        row("MN", name="nrow", sd="up", butted=True),
        tap("vss", name="ringbot", contact_rows=2),
        name="guard",
    )
    if not p.second_ring:
        return guard
    return ring(
        tap("vdd", name="outer_top"),
        *guard,
        tap("vdd", name="outer_bot"),
        name="second",
    )


def place_stage(layout: Layout, p: BuckStageParameters) -> NativeRows:
    """The rows that the pictures route: MP's two rows either side of their
    n-well's tap, a well tap beyond each, and MN's row in its rings, the
    rails that the sources strap to as tall as the parameters state. Each row of
    transistors butts its sources at its ends to taps, as GF180MCU's LU.8
    asks; the ring's top tap, beside MN's sources, holds four rows of
    contacts and its bottom two."""
    rail = _nm(p, "rail_width")
    mp = (
        tap("vdd", name="vdd_upper"),
        row("MP", name="upper", sd="down", butted=True),
        tap("vdd", name="mid", rail_width=rail),
        row("MP", name="lower", sd="up", butted=True),
        tap("vdd", name="vdd_lower"),
    )
    return layout.place_rows(*mp, *_mn(p, rail))


def expansion(p: BuckStageParameters, native: NativeRows) -> Expansion:
    """The pictures on the rows, with the parameters' widths."""
    picture = stack(MP_ROWS, MN_SECOND_RING if p.second_ring else MN_RING)
    return expand(parse(picture), native, name="buck_stage", techniques=techniques(p))


@layout(schematic=buck_stage)
def buck_stage_layout(p: BuckStageParameters, layout: Layout) -> None:
    """MP's fingers in two rows either side of the tap of their n-well, a
    well tap beyond each, and MN's in a row in a guard ring below them, in
    a second ring where the parameters ask."""
    native = place_stage(layout, p)
    if p.second_ring:
        # The guard ring's vss landing, S's, left of the outer ring's vdd
        # landing, W's, as the picture draws them: the order completion
        # takes either side where the two rails' landings can't stand a line
        # apart, and with W's left of S's, vss's m1 rail on gf180mcuD carries
        # 1.03 of its electromigration limit where vss's strap meets it.
        layout.state(
            order(
                "ringtop.landing",
                "outer_top.landing",
                "left of",
                layers=("via2", "m2", "m3"),
            )
        )
    draw(layout, expansion(p, native), native)
