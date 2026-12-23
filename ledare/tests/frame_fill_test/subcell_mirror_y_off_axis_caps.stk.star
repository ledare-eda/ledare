# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Refusal probe: a script subcell calling `mirrored_fill(axis = "off_axis")`
centred on `c1`'s contact alongside `place_rows([c1, c2], images = [(c1, c2)])`
must check the explicit `axis` against the passive pair's midpoint and refuse on
disagreement before writing `Geometry.twice_axis_y`."""

top = "m5" if pdk() == "gf180mcuD" else "m4"
col = "m3"

def caps():
    """Names an off-axis correspondence alongside paired capacitor rows `c1` and `c2`.

    Returns:
      The authored physical interface.
    """
    mirrored_fill(axis = "off_axis")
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
    correspondence("off_axis", [(c1_com, c1_com)], kind = "mirror_y", about = (c1_com, c1_com))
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

def layout():
    """Places the off-axis subcell in `left` with `axis = stage`.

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
