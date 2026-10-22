"""The current mirror's routing, drawn.

The output collects the iout drains in the channel above the tap, on m2 or,
in ROUTING_M3, on m3; the vss sources strap down to the rail, and the iin
sd contacts strap to their gate bars, which one m1 bus joins.
"""

from __future__ import annotations

from typing import Literal

from ic.ledare.layout.routing.pictures import Picture, parse

ROUTING = """
mirror [ vss.sd ↓ @vss             iin.sd+g @iin             ]  # M2 M1 M2
           iout.sd ↓ ━━━━━━━━━━━━@iout━━━━━━━━━━━━ iout.sd ↓
ground [───────────────────────── vss ─────────────────────────]
"""

ROUTING_M3 = """
mirror [ vss.sd ↓ @vss             iin.sd+g @iin             ]  # M2 M1 M2
           iout.sd ↓ ════════════@iout════════════ iout.sd ↓
ground [───────────────────────── vss ─────────────────────────]
"""


def routing(layer: Literal["m2", "m3"] = "m2") -> Picture:
    """The mirror's picture, with its output on ``layer``."""
    return parse(ROUTING if layer == "m2" else ROUTING_M3)
