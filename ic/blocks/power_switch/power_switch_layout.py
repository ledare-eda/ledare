"""Layout generator for the power switch, routed from its picture."""

from __future__ import annotations

from ic.blocks.power_switch.power_switch import power_switch
from ic.blocks.power_switch.power_switch_pb2 import PowerSwitchParameters
from ic.ledare import units
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows, layout, row, tap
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
# The rail and vdd's and vvdd's tracks and columns carry the domain's
# current: the parameters state their widths (`width`, and the rail's,
# `place_rows(..., rail_widths=...)`), and where the wide wires meet, the lowering
# draws arrays of cuts.
ROUTING = """
                    G           V               O
top                 ↑           ↑
                    ║@sleep     ║@vdd
upper     [         •━━━━━━━━━━━║━━━ sleep.g↑        ]  # MP
          [         ║ vdd.sd↓   ║                    ]
                    ║ vvdd.sd↓ ━║━━━━━━━━━━━━━━━━━━━•
mid       [─────────║───────────•──── vdd ──────────║─]
                    ║ vvdd.sd↑ ━━━━━━━━━━━━━━━━━━━━━•
lower     [         ║ vdd.sd↑                       ║ ]  # MP
          [         •━━━━━━━━━━━━━ sleep.g↓         ║ ]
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
    """The width of vdd's and vvdd's wires from m2 up, which the parameters
    state; none, each layer's least, where they don't."""
    wide = _nm(p, "wire_width")
    return (width(("vdd", "vvdd"), wide),) if wide is not None else ()


def place_switch(layout: Layout, p: PowerSwitchParameters) -> NativeRows:
    """The rows that ROUTING routes, the rail between them as tall as the
    parameters state, the gaps auto: as far apart as the routing needs,
    which the lowering derives from the widths."""
    rail = _nm(p, "rail_width")
    return layout.place_rows(
        row("MP", name="upper", sd="down"),
        tap("vdd", name="mid"),
        row("MP", name="lower", sd="up"),
        rail_widths={"mid": rail} if rail is not None else {},
    )


def expansion(p: PowerSwitchParameters, native: NativeRows) -> Expansion:
    """ROUTING on the rows, with the parameters' widths."""
    return expand(parse(ROUTING), native, name="power_switch", techniques=techniques(p))


@layout(schematic=power_switch)
def power_switch_layout(p: PowerSwitchParameters, layout: Layout) -> None:
    """The switch's fingers in two rows either side of the tap of their
    n-well, whose rail their sources strap to, and left of them a substrate
    tap, vss's pin, drawn after the routing, which may place the rows again
    wider."""
    native = place_switch(layout, p)
    draw(layout, expansion(p, native), native)
    placed = layout.native_rows
    assert placed is not None
    box = placed.bbox
    x1 = box.x0 - _SUBSTRATE_NM
    rail = layout.substrate_tap(
        "vss", x1 - _SUBSTRATE_LENGTH_NM, x1, (box.y0 + box.y1) // 2
    )
    layout.pin("vss", rail.layer, rail.rect)
