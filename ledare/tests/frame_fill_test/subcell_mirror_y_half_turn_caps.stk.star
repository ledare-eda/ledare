# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Refusal probe: a script subcell that calls `mirrored_fill()` and pairs two
capacitor rows under `half_turn` (`images = [(c1, c2, "half_turn")]`) must
be refused at the host on both PDKs — `half_turn` flips contacts across `x` as
well as `y`, so it is not horizontal reflection (`mirror_y`) evidence."""

top = "m5" if pdk() == "gf180mcuD" else "m4"
col = "m3"

def caps():
    """C1 and C2 paired under `half_turn` inside a `mirrored_fill()` subcell.

    Returns:
      The authored physical interface.
    """
    mirrored_fill()
    c1 = capacitors("c1", "C1", contacts = "right")
    c2 = capacitors("c2", "C2", contacts = "left")
    place_rows(
        [
            c1,
            c2,
        ],
        images = [(c1, c2, "half_turn")],
    )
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
    return interface(
        exports = [
            expose(net("com"), run(com_mid)),
            expose(net("outn"), contacts(c1, net("outn"))[0]),
            expose(net("outp"), contacts(c2, net("outp"))[0]),
        ],
    )

def layout():
    """Places the half_turn capacitor subcell frame beside an unmirrored neighbour frame.

    Returns:
      The authored physical interface.
    """
    stage = cell("stage", subcell(caps))
    left = frame(
        "left",
        [stage],
        mirrored_fill = True,
        axis = stage,
    )
    cb = capacitors("cb", "CB", contacts = "right")
    side = frame(
        "side",
        [
            cb,
            rail("tie", net("vss")),
        ],
    )
    place_rows([left, side], gaps = [least_gap(left, side, 6000)], align = "bottom")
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
            expose(port("com"), contacts(stage, net("com"))[0]),
            expose(port("outn"), contacts(stage, net("outn"))[0]),
            expose(port("outp"), contacts(stage, net("outp"))[0]),
            expose(port("cb_a"), contacts(cb, net("cb_a"))[0]),
            expose(port("cb_b"), contacts(cb, net("cb_b"))[0]),
            expose(port("vss"), vss_rail),
        ],
    )
