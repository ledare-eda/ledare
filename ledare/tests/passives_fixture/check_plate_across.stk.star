# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""check_plate_legs.stk.star's capacitor placed twice, side by side, and
check_resistor.stk.star's wide resistor, a block of its own, right under
them, between their pins of vss; and a parent's wire of vss, both bottom
plates' net and the resistor's body's, on gf180mcuD's plates' metal, m4,
from each capacitor's pin of vss, at the block's edge, down to a bridge
between them across the resistor's block, at the height that the
parameters state for vss's pin at the parent's left edge, which the bridge
reaches: there it crosses the resistor's block from its left side to its
right through the block's interior, beyond the ring at its edge that its
fill keeps clear. The bridge makes the two plates one to the decks. The
resistor's body joins it from its rail below through m5 and a via4 down to
it, as MIMTM.10 lets no via3 touch the plates' Metal4."""

def layout():
    """Place the capacitors over the resistor and join their pins of vss across it.

    Returns:
      The authored physical interface.
    """
    caps = cells("caps", "X1 X2")
    wide = cell("wide", part("R1"))
    place_rows(
        [caps, wide],
        gaps = [exact_gap(caps, wide, 0)],
    )
    left, right = contacts(caps, net("vss"))
    edge = boundary("edge", layer = "m4", side = "left")
    j1 = junction("left", layer = "m4")
    j2 = junction("right", layer = "m4")
    middle = via("middle", bottom = "m4", top = "m5")
    segment("stub1", left, j1, layer = "m4", direction = "down")
    segment("stub2", right, j2, layer = "m4", direction = "down")
    incoming = segment("incoming", edge, j1, layer = "m4", direction = "right")
    segment("both1", j1, middle, layer = "m4", direction = "right")
    segment("both2", middle, j2, layer = "m4", direction = "right")
    body = land("body", contacts(wide, net("vss"))[0], top = "m5")
    segment("tie", body, middle, layer = "m5", direction = "up")
    statement(line_at(midline(incoming), y = p().pin_y))
    return interface(
        exports = [
            expose(port("b1"), contacts(caps, net("b1"))[0]),
            expose(port("b2"), contacts(caps, net("b2"))[0]),
            expose(port("ra"), contacts(wide, net("ra"))[0]),
            expose(port("rb"), contacts(wide, net("rb"))[0]),
            expose(port("vss"), incoming),
        ],
    )
