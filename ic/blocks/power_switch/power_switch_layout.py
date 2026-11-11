"""Layout generator for the power switch, routed from its picture."""

from __future__ import annotations

from ic.blocks.power_switch.power_switch import power_switch
from ic.blocks.power_switch.power_switch_pb2 import PowerSwitchParameters
from ic.ledare import units
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    layout,
    row,
    single_cuts,
    tap,
)
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Stated,
    draw,
    expand,
    parse,
    width,
)

# The switch's fingers are in two rows, turned away from the tap of their
# n-well between them: each row's sources strap on m1 to the tap's rail,
# vdd, and its drains collect on a track between the row and the rail,
# vvdd's. vdd's column (V) lands on the rail and rises to the top edge as
# its pin, and vvdd's (O) joins the two tracks at their last contacts and
# falls to the bottom edge as its pin, so that the domain's current flows
# in at the top and out at the bottom. The gates, one contact per row, on
# the rows' outer sides, join on sleep's column (G), its pin at the top.
# Beyond each row's gates is a well tap of its own, `vdd_upper` and
# `vdd_lower`, as the track between each row and the rail keeps the row's
# gate side 7.48 um from the rail's taps on sky130A, where every point of a
# diffusion must be within 6 um of one (decisions/blocks.md, "The power
# switch has a well tap beyond each row's gates, ..."). vdd's column W
# joins them to the rail, away from G: a landing of V's on them would
# stand beside G's via to the gates' contact, which would hold the tap row
# further from the row than the 6 um let it move. W carries no current, so
# it is on m4, at its least.
# The rail and vdd's and vvdd's tracks and columns on m2 and m3 carry the
# domain's current: the parameters state their widths (`width`, on m2 and
# m3, and the rail's, `tap(..., rail_width=...)`), and where the
# wide wires meet, the lowering draws arrays of cuts, V's landing on the
# rail among them, whose only m2 is its pads.
ROUTING = """
                    G           V              W    O
top                 ↑           ↑
                    ║@sleep     ║@vdd
vdd_upper [─────────║───────────║──── vdd ─────•──────]
upper     [         •━━━━━━━━━━━║━━━ sleep.g↑  ┇     ]  # MP
          [         ║ vdd.sd↓   ║              ┇     ]
                    ║ vvdd.sd↓ ━║━━━━━━━━━━━━━━┇━━━━•
mid       [─────────║───────────•──── vdd ─────•────║─]
                    ║ vvdd.sd↑ ━━━━━━━━━━━━━━━━┇━━━━•
lower     [         ║ vdd.sd↑                  ┇    ║ ]  # MP
          [         •━━━━━━━━━━━━━ sleep.g↓    ┇    ║ ]
vdd_lower [────────────────────────── vdd ─────•────║─]
                                                    ║@vvdd
bottom                                              ↓
"""

# The substrate tap left of the rows: how far from their wells, and how
# long, in nm.
_SUBSTRATE_NM = 1000
_SUBSTRATE_LENGTH_NM = 1500


def _nm(p: PowerSwitchParameters, field: str) -> int | None:
    """A length of the parameters in nm; None where it is unset, for the
    least (a sweep clears it: `clear` in ic/ledare/sweep/sweep.proto)."""
    if not p.HasField(field):
        return None
    nm = units.length_nm(getattr(p, field))
    if nm <= 0:
        raise LayoutError(f"{field} is {nm} nm; unset, it is the least")
    return nm


def techniques(p: PowerSwitchParameters) -> tuple[Stated, ...]:
    """The width of vdd's and vvdd's wires on m2 and m3, which the
    parameters state, and of vdd's landings' pads there, which hold arrays
    of cuts below V; none, each layer's least, where they don't. W, on m4,
    which carries no current, keeps its least."""
    wide = _nm(p, "wire_width")
    if wide is None:
        return ()
    return (width(("vdd", "vvdd"), wide, layers=("m2", "m3")),)


# The vias at the ends of the drains' tracks, which at the least width on
# sky130A have no room for a second cut.
_TRACK_ENDS = ("lower.vvdd.sd.collect.via0", "upper.vvdd.sd.collect.via0")


def cut_statements(p: PowerSwitchParameters, pdk_name: str) -> tuple[Stated, ...]:
    """At the least width on sky130A, the vias at the ends of the drains'
    tracks keep one cut, which their pads have no room beside the
    contacts' for a second: each is its own choice then, rather than one
    of its track's, which the lowering chooses alike (decisions/
    authored_routing.md, "A via's group follows from the IR by a fixed
    rule, ..."), so that the rest of each track's vias take two cuts
    (README.md, "Widths")."""
    if _nm(p, "wire_width") is not None or pdk_name != "sky130A":
        return ()
    return (
        single_cuts(
            "vvdd",
            at=_TRACK_ENDS,
            why="the vias at the ends of the drains' tracks have no room for a "
            "second cut beside the contacts' at the least width",
        ),
    )


def place_switch(layout: Layout, p: PowerSwitchParameters) -> NativeRows:
    """The rows that ROUTING routes, the rail between them as tall as the
    parameters state, and a well tap beyond each, the gaps auto: as far
    apart as the routing needs, which the lowering derives from the widths,
    and the taps let it."""
    rail = _nm(p, "rail_width")
    return layout.place_rows(
        tap("vdd", name="vdd_upper"),
        row("MP", name="upper", sd="down"),
        tap("vdd", name="mid", rail_width=rail),
        row("MP", name="lower", sd="up"),
        tap("vdd", name="vdd_lower"),
    )


def expansion(p: PowerSwitchParameters, native: NativeRows) -> Expansion:
    """ROUTING on the rows, with the parameters' widths."""
    return expand(parse(ROUTING), native, name="power_switch", techniques=techniques(p))


@layout(schematic=power_switch)
def power_switch_layout(p: PowerSwitchParameters, layout: Layout) -> None:
    """The switch's fingers in two rows either side of the tap of their
    n-well, whose rail their sources strap to, a well tap beyond each, and
    left of them a substrate tap, vss's pin, drawn after the routing, which
    may place the rows again wider."""
    stated = cut_statements(p, layout.pdk.name)
    if stated:
        layout.state(*stated)
    native = place_switch(layout, p)
    draw(layout, expansion(p, native), native)
    placed = layout.native_rows
    assert placed is not None
    box = placed.bbox
    x1 = box.x0 - _SUBSTRATE_NM
    rail = layout.substrate_tap(
        "vss",
        x1 - _SUBSTRATE_LENGTH_NM,
        x1,
        layout.tech.snap_down((box.y0 + box.y1) // 2),
    )
    layout.pin("vss", rail.layer, rail.rect)
