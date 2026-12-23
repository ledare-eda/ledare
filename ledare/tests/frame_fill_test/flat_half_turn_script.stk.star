# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Flat multi-frame procedural layout whose `left` frame establishes its
top-to-bottom fill axis height from `images = [(c1, c2, "half_turn")]`
without an explicit `axis` (keeping flat frames' midpoint behaviour while
subcells refuse `half_turn` `images`), beside an unmirrored `side` frame."""

top = "m5" if pdk() == "gf180mcuD" else "m4"
col = "m3"

def layout():
    """Places a half_turn capacitor pair frame beside an unmirrored frame.

    Returns:
      The authored physical interface.
    """
    c1 = capacitors("c1", "C1", contacts = "right")
    c2 = capacitors("c2", "C2", contacts = "left")
    left = frame(
        "left",
        [c1, c2],
        mirrored_fill = True,
        images = [(c1, c2, "half_turn")],
    )
    cb = capacitors("cb", "CB", contacts = "right")
    side = frame(
        "side",
        [
            cb,
            rail("tie", net("vss")),
        ],
    )
    place_rows([left, side], gaps = [least_gap(left, side, 20000)], align = "bottom")
    [c1_com] = contacts(c1, net("com"))
    [c2_com] = contacts(c2, net("com"))
    com_drop = via("com.drop", bottom = col, top = top)
    bend = via("com.bend", bottom = col, top = top)
    com_run = segment("c1.com.run", c1_com, com_drop, layer = top, direction = "right")
    com_down = segment("com.down", com_drop, bend, layer = col, direction = "down")
    lower = image(
        "lower_side",
        [com_drop, bend, com_run, com_down],
        kind = "half_turn",
        attach = {c1_com: c2_com},
        about = (c1_com, c2_com),
    )
    com_mid = segment(
        "com.mid",
        bend,
        lower.counterpart(bend),
        layer = top,
        direction = "left",
    )
    left_to_right(bound(c1), com_down)
    left_to_right(lower.counterpart(com_down), bound(c2))
    top_to_bottom(bound(c1), com_mid)
    top_to_bottom(com_mid, bound(c2))
    vss_rail = segment(
        "vss.rail",
        route_point("tie.right", source = "tie.rail"),
        boundary("vss.right", layer = "m1", side = "right"),
        layer = "m1",
        direction = "right",
        continues = True,
    )
    return interface(
        exports = [
            expose(port("com"), run(com_mid)),
            expose(port("outn"), contacts(c1, net("outn"))[0]),
            expose(port("outp"), contacts(c2, net("outp"))[0]),
            expose(port("cb_a"), contacts(cb, net("cb_a"))[0]),
            expose(port("cb_b"), contacts(cb, net("cb_b"))[0]),
            expose(port("vss"), vss_rail),
        ],
    )
