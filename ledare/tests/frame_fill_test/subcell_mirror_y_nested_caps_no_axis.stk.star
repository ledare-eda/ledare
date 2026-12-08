# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Refusal probe: a wrapper placing a `top_to_bottom` capacitor-pair subcell
without calling `top_to_bottom(axis = "inner")` itself composes verified pair
credits but declares no top-to-bottom axis of its own, so a parent frame
relying on `axis = "stage"` must be refused at the host before draw."""

top = "m5" if pdk() == "gf180mcuD" else "m4"
col = "m3"

def caps():
    """C1 and C2 in two capacitor rows with no middle rail, mirrored top to bottom."""
    top_to_bottom()
    place_rows(
        [
            capacitors("c1", "C1", contacts = "right"),
            capacitors("c2", "C2", contacts = "right"),
        ],
        images = [("c1", "c2")],
    )
    [c1_com] = contacts("c1", "com")
    [c2_com] = contacts("c2", "com")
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
    export("com", com_mid, run = True)
    export("outn", contacts("c1", "outn")[0])
    export("outp", contacts("c2", "outp")[0])
    left_of(bound("c1"), com_mid, name = "c1.com")
    left_of(bound("c2"), com_mid, name = "c2.com")

def wrapper():
    """Wraps `caps` alone without calling `top_to_bottom(axis = "inner")`."""
    place_rows([cells("inner", caps)])
    for net in ["com", "outn", "outp"]:
        export(net, contacts("inner", net)[0])

def layout():
    """Relies on `wrapper` as `axis = "stage"` though `wrapper` states no axis of its own."""
    left = frame(
        "left",
        [cells("stage", wrapper)],
        top_to_bottom = True,
        axis = "stage",
    )
    side = frame(
        "side",
        [
            capacitors("cb", "CB", contacts = "right"),
            rail("tie", "vss"),
        ],
    )
    place_rows([left, side], gaps = [least_gap("left", "side", 6000)], align = "bottom")
    export("com", contacts("stage", "com")[0])
    export("outn", contacts("stage", "outn")[0])
    export("outp", contacts("stage", "outp")[0])
    export("cb_a", contacts("cb", "cb_a")[0])
    export("cb_b", contacts("cb", "cb_b")[0])
    vss_rail = segment(
        "vss.rail",
        terminal("tie.right", source = "tie.rail"),
        boundary("vss.right", layer = "m1", side = "right"),
        layer = "m1",
        direction = "right",
        continues = True,
    )
    export("vss", vss_rail)
