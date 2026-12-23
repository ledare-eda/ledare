# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural counterpart of `framed_images.stk`: a `mirrored_fill = True`
resistor frame with `images = [(r1, r2)]` and no `axis` keyword
(establishing its strip axis height from its resistor row images alone), beside
an unmirrored capacitor frame (`side`)."""

def layout():
    """Places a mirror_y resistor frame beside an unmirrored capacitor frame.

    Returns:
      The authored physical interface.
    """
    r1 = resistors("r1", "R1", tap = "down")
    r2 = resistors("r2", "R2", tap = "up", turned = [part("R2")])
    res = frame(
        "res",
        [
            r1,
            r2,
        ],
        images = [(r1, r2)],
        mirrored_fill = True,
    )
    cb = capacitors("cb", "CB", contacts = "right")
    side = frame(
        "side",
        [cb],
    )
    place_rows([res, side], gaps = [least_gap(res, side, 6000)], align = "bottom")

    [r1_com] = contacts(r1, net("com"))
    [r2_com] = contacts(r2, net("com"))
    r1_body = route_point("r1.body", source = "r1.rail")
    r2_body = route_point("r2.body", source = "r2.rail")

    v_r1_com = via("r1.com.via", bottom = "m1", top = "m2", at = r1_com)
    v_com_drop = via("r1.com.drop", bottom = "m2", top = "m3")
    s_r1_com = segment("r1.com.seg", v_com_drop, v_r1_com, layer = "m2", direction = "right")
    com_top = segment(
        "com.top",
        v_com_drop,
        boundary("com.top.edge", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )

    v_r1_body = via("r1.body.via", bottom = "m1", top = "m2", at = r1_body)
    v_vss_drop = via("r1.vss.drop", bottom = "m2", top = "m3")
    s_r1_body = segment("r1.body.seg", v_r1_body, v_vss_drop, layer = "m2", direction = "right")
    vss_top = segment(
        "vss.top",
        v_vss_drop,
        boundary("vss.top.edge", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )

    lower = image(
        "lower_side",
        [v_r1_com, v_com_drop, s_r1_com, com_top, v_r1_body, v_vss_drop, s_r1_body, vss_top],
        kind = "mirror_y",
        attach = {r1_com: r2_com, r1_body: r2_body},
        about = (r1_com, r2_com),
    )

    com_mid = segment(
        "com.mid",
        lower.counterpart(v_com_drop),
        v_com_drop,
        layer = "m3",
        direction = "up",
    )
    vss_mid = segment(
        "vss.mid",
        lower.counterpart(v_vss_drop),
        v_vss_drop,
        layer = "m3",
        direction = "up",
    )

    left_to_right(com_mid, bound(r1), vss_mid, name = "r1.cols")
    left_to_right(com_mid, bound(r2), vss_mid, name = "r2.cols")
    left_to_right(vss_mid, bound(cb), name = "cb.side")

    return interface(
        exports = [
            expose(port("com"), run(com_mid)),
            expose(port("vss"), run(vss_mid)),
            expose(port("outn"), contacts(r1, net("outn"))[0]),
            expose(port("outp"), contacts(r2, net("outp"))[0]),
            expose(port("cb_a"), contacts(cb, net("cb_a"))[0]),
            expose(port("cb_b"), contacts(cb, net("cb_b"))[0]),
        ],
    )
