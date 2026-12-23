# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Nested top-to-bottom capacitor-pair subcell wrapper (proposals/done/frame_fill.md,
step 9): `caps` calls `mirrored_fill()` before `place_rows([c1, c2], images =
[("c1", "c2")])`, `wrapper` wraps `caps` and explicitly declares
`mirrored_fill(axis = inner)` before `place_rows([cell("inner", subcell(caps))])` so
its own drawing records `twice_axis_y` while composing verified
`top_to_bottom_devices` from `caps`, and `layout` places `wrapper` in `left`
with `mirrored_fill = True, axis = stage` beside an unmirrored `side` frame."""

top = "m5" if pdk() == "gf180mcuD" else "m4"
col = "m3"

def caps():
    """C1 and C2 in two capacitor rows with no middle rail, mirrored top to bottom.

    Returns:
      The authored physical interface.
    """
    mirrored_fill()
    c1 = capacitors("c1", "C1", contacts = "right")
    c2 = capacitors("c2", "C2", contacts = "right")
    place_rows(
        [
            c1,
            c2,
        ],
        images = [(c1, c2)],
    )
    [c1_com] = contacts(c1, net("com"))
    [c2_com] = contacts(c2, net("com"))
    com_drop = via("com.drop", bottom = col, top = top)
    com_run = segment("c1.com.run", c1_com, com_drop, layer = top, direction = "right")
    com_top = segment(
        "com.top",
        com_drop,
        boundary("com.top.edge", layer = col, side = "top"),
        layer = col,
        direction = "up",
    )
    lower = image(
        "lower_side",
        [com_drop, com_run, com_top],
        kind = "mirror_y",
        attach = {c1_com: c2_com},
        about = (c1_com, c2_com),
    )
    com_mid = segment(
        "com.mid",
        lower.counterpart(com_drop),
        com_drop,
        layer = col,
        direction = "up",
    )
    left_to_right(bound(c1), com_mid, name = "c1.com")
    left_to_right(bound(c2), com_mid, name = "c2.com")
    return interface(
        exports = [
            expose(net("com"), run(com_mid)),
            expose(net("outn"), contacts(c1, net("outn"))[0]),
            expose(net("outp"), contacts(c2, net("outp"))[0]),
        ],
    )

def wrapper():
    """Wraps `caps` alone and explicitly carries its axis with `mirrored_fill(axis = inner)`.

    Returns:
      The authored physical interface.
    """
    inner = cell("inner", subcell(caps))
    mirrored_fill(axis = inner)
    place_rows([inner])
    return interface(
        exports = [
            expose(net(signal), contacts(inner, net(signal))[0])
            for signal in ["com", "outn", "outp"]
        ],
    )

def layout():
    """Places the wrapped mirror_y capacitor subcell beside an unmirrored neighbour frame.

    Returns:
      The authored physical interface.
    """
    stage = cell("stage", subcell(wrapper))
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
