# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Refusal probe: a script subcell that calls `top_to_bottom()` and pairs two
capacitor rows under `half_turn` (`images = [(c1, c2, "half_turn")]`) must
be refused at the host on both PDKs — `half_turn` flips contacts across `x` as
well as `y`, so it is not horizontal reflection (`mirror_y`) evidence."""

top = "m5" if pdk() == "gf180mcuD" else "m4"
col = "m3"

def caps():
    """C1 and C2 paired under `half_turn` inside a `top_to_bottom()` subcell.

    Returns:
      The authored physical interface.
    """
    top_to_bottom()
    c1 = capacitors("c1", "C1", contacts = "right")
    c2 = capacitors("c2", "C2", contacts = "left")
    place_rows(
        [
            c1,
            c2,
        ],
        images = [(c1, c2, "half_turn")],
    )
    [c1_com] = contacts(c1, "com")
    [c2_com] = contacts(c2, "com")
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
    left_of(bound(c1), com_down)
    left_of(lower.counterpart(com_down), bound(c2))
    above(bound(c1), com_mid)
    above(com_mid, bound(c2))
    return interface(
        ports = [
            port("com", run(com_mid)),
            port("outn", contacts(c1, "outn")[0]),
            port("outp", contacts(c2, "outp")[0]),
        ],
    )

def layout():
    """Places the half_turn capacitor subcell frame beside an unmirrored neighbour frame.

    Returns:
      The authored physical interface.
    """
    stage = cells("stage", caps)
    left = frame(
        "left",
        [stage],
        top_to_bottom = True,
        axis = stage,
    )
    cb = capacitors("cb", "CB", contacts = "right")
    side = frame(
        "side",
        [
            cb,
            rail("tie", "vss"),
        ],
    )
    place_rows([left, side], gaps = [least_gap(left, side, 6000)], align = "bottom")
    vss_rail = segment(
        "vss.rail",
        terminal("tie.right", source = "tie.rail"),
        boundary("vss.right", layer = "m1", side = "right"),
        layer = "m1",
        direction = "right",
        continues = True,
    )
    return interface(
        ports = [
            port("com", contacts(stage, "com")[0]),
            port("outn", contacts(stage, "outn")[0]),
            port("outp", contacts(stage, "outp")[0]),
            port("cb_a", contacts(cb, "cb_a")[0]),
            port("cb_b", contacts(cb, "cb_b")[0]),
            port("vss", vss_rail),
        ],
    )
