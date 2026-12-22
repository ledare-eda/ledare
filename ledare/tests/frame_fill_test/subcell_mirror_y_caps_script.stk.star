# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural counterpart of `subcell_mirror_y_caps.stk`
(proposals/done/frame_fill.md, step 9): a subcell `caps` that calls
`top_to_bottom()` (omitting `axis`, with no middle rail) before
`place_rows([c1, c2], images = [(c1, c2)])`, recording `Part.top_to_bottom`,
`Part.top_to_bottom_devices`, and `Geometry.twice_axis_y` from its single-frame
`images`; placed by the parent's `left` frame with `top_to_bottom = True,
axis = stage` beside an unmirrored `side` frame."""

top = "m5" if pdk() == "gf180mcuD" else "m4"
col = "m3"

def caps():
    """C1 and C2 in two capacitor rows with no middle rail, mirrored top to bottom.

    Returns:
      The authored physical interface.
    """
    top_to_bottom()
    c1 = capacitors("c1", "C1", contacts = "right")
    c2 = capacitors("c2", "C2", contacts = "right")
    place_rows(
        [
            c1,
            c2,
        ],
        images = [(c1, c2)],
    )
    [c1_com] = contacts(c1, "com")
    [c2_com] = contacts(c2, "com")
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
    left_of(bound(c1), com_mid, name = "c1.com")
    left_of(bound(c2), com_mid, name = "c2.com")
    return interface(
        ports = [
            port("com", run(com_mid)),
            port("outn", contacts(c1, "outn")[0]),
            port("outp", contacts(c2, "outp")[0]),
        ],
    )

def layout():
    """Places the mirror_y capacitor subcell frame beside an unmirrored neighbour frame.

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
