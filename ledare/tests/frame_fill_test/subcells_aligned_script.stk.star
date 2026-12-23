# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Procedural layout aligning two dual-axis subcells of deliberately different
heights and an unmirrored bias frame's ground rail at one shared horizontal axis
via `place_rows([left, right, bias], align = (stage_a, stage_b, ground_c))`
(proposals/done/frame_fill.md, step 11)."""

_PIN_WIDTH = 330 if pdk() == "sky130A" else 0

def _quad(m1, m2, m3, m4, g1l, g1r, d1l, d1r, g2l, g2r, d2l, d2r, inner_gap):
    """One dual-axis quad: `m1 | m2` over `tie` over `m3 | m4`."""
    top = rail("top", net("vss"))
    upper = row("upper", m1 + " | " + m2, sd = "up")
    tie = rail("tie", net("vss"))
    lower = row("lower", m3 + " | " + m4, sd = "down")
    rows = [top, upper, tie, lower, rail("bottom", net("vss"))]
    place_rows(
        rows,
        gaps = [
            exact_gap(upper, tie, inner_gap),
            exact_gap(tie, lower, inner_gap),
        ],
    )
    mirrored_fill(axis = tie)

    # Left vertical m3 vss rail through bottom, tie, and top rails, mirrored across x = 0.
    v_bot = via("bot.vl.via", bottom = "m1", top = "m3")
    v_tie = via("tie.vl.via", bottom = "m1", top = "m3")
    v_top = via("top.vl.via", bottom = "m1", top = "m3")
    t_bot_l = route_point("bot.vl", source = "bottom.rail")
    t_tie_l = route_point("tie.vl", source = "tie.rail")
    t_top_l = route_point("top.vl", source = "top.rail")
    r_bot = segment(
        "bot.vl.run",
        t_bot_l,
        v_bot,
        layer = "m1",
        direction = "left",
        continues = True,
    )
    r_tie = segment(
        "tie.vl.run",
        t_tie_l,
        v_tie,
        layer = "m1",
        direction = "left",
        continues = True,
    )
    r_top = segment(
        "top.vl.run",
        t_top_l,
        v_top,
        layer = "m1",
        direction = "left",
        continues = True,
    )
    b_vl_bot = boundary("vl.bot", layer = "m3", side = "bottom")
    b_vl_top = boundary("vl.top", layer = "m3", side = "top")
    vl_b = segment(
        "vl.b",
        b_vl_bot,
        v_bot,
        layer = "m3",
        direction = "up",
        min_width = _PIN_WIDTH,
    )
    vl_lo = segment("vl.lo", v_bot, v_tie, layer = "m3", direction = "up", min_width = _PIN_WIDTH)
    vl_hi = segment("vl.hi", v_tie, v_top, layer = "m3", direction = "up", min_width = _PIN_WIDTH)
    vl_t = segment(
        "vl.t",
        v_top,
        b_vl_top,
        layer = "m3",
        direction = "up",
        min_width = _PIN_WIDTH,
    )
    vl_parts = [v_bot, v_tie, v_top, r_bot, r_tie, r_top, b_vl_bot, b_vl_top, vl_b, vl_lo, vl_hi, vl_t]
    for held in rows:
        left_to_right(vl_hi, bound(held), name = held.name + ".left")

    # Tie upper and lower sources to top and bottom rails.
    for k, s in enumerate(contacts(upper, net("vss"))):
        p = route_point("u_s%d" % k, source = "top.rail")
        segment("u_s%d.run" % k, s, p, layer = "m1", direction = "up")
    for k, s in enumerate(contacts(lower, net("vss"))):
        p = route_point("l_s%d" % k, source = "bottom.rail")
        segment("l_s%d.run" % k, p, s, layer = "m1", direction = "up")

    # Route upper-left half (m1: g1l and d1l to left), mirror left-right then top-bottom.
    u_g_l = gate(upper, net(g1l))
    u_d_l = contacts(upper, net(d1l))
    u_g_r = gate(upper, net(g1r))
    u_d_r = contacts(upper, net(d1r))
    l_g_l = gate(lower, net(g2l))
    l_d_l = contacts(lower, net(d2l))
    l_g_r = gate(lower, net(g2r))
    l_d_r = contacts(lower, net(d2r))

    ug_vias = [via("ug%d.via" % k, bottom = "m1", top = "m2") for k in range(len(u_g_l))]
    ug_stubs = [
        segment("ug%d.stub" % k, v, c, layer = "m1", direction = "up")
        for k, (c, v) in enumerate(zip(u_g_l, ug_vias))
    ]
    ug_edge = boundary("ug.edge", layer = "m2", side = "left")
    ug_nodes = [ug_edge] + ug_vias
    ug_segs = [
        segment("ug.run%d" % k, ug_nodes[k], ug_nodes[k + 1], layer = "m2", direction = "right")
        for k in range(len(ug_nodes) - 1)
    ]

    ud_vias = [via("ud%d.via" % k, bottom = "m1", top = "m2") for k in range(len(u_d_l))]
    ud_stubs = [
        segment("ud%d.stub" % k, c, v, layer = "m1", direction = "up")
        for k, (c, v) in enumerate(zip(u_d_l, ud_vias))
    ]
    ud_edge = boundary("ud.edge", layer = "m2", side = "left")
    ud_nodes = [ud_edge] + ud_vias
    ud_segs = [
        segment("ud.run%d" % k, ud_nodes[k], ud_nodes[k + 1], layer = "m2", direction = "right")
        for k in range(len(ud_nodes) - 1)
    ]

    top_to_bottom(ud_segs[0], bound(upper), name = "ud.above")
    top_to_bottom(bound(top), ud_segs[0], name = "ud.below_top")
    top_to_bottom(bound(upper), ug_segs[0], name = "ug.below")
    top_to_bottom(ug_segs[0], bound(tie), name = "ug.above_tie")

    # Mirror upper-left wiring and vl across x = 0 to form upper-right wiring and vr.
    att_x = {
        t_bot_l: route_point("bot.vr", source = "bottom.rail"),
        t_tie_l: route_point("tie.vr", source = "tie.rail"),
        t_top_l: route_point("top.vr", source = "top.rail"),
    }
    for left_t, right_t in zip(u_g_l, reversed(u_g_r)):
        att_x[left_t] = right_t
    for left_t, right_t in zip(u_d_l, reversed(u_d_r)):
        att_x[left_t] = right_t
    left_sig = ug_vias + ug_stubs + [ug_edge] + ug_segs + ud_vias + ud_stubs + [ud_edge] + ud_segs
    right_half = image(
        "right_half",
        vl_parts + left_sig,
        kind = "mirror_x",
        attach = att_x,
        about = (u_g_l[0], u_g_r[-1]),
    )
    vr_hi = right_half.counterpart(vl_hi)
    for held in rows:
        left_to_right(bound(held), vr_hi, name = held.name + ".right")

    # Mirror upper wiring across horizontal axis (tie) to lower half.
    att_y = {}
    for upper_t, lower_t in zip(u_g_l, l_g_l):
        att_y[upper_t] = lower_t
    for upper_t, lower_t in zip(u_d_l, l_d_l):
        att_y[upper_t] = lower_t
    for upper_t, lower_t in zip(u_g_r, l_g_r):
        att_y[upper_t] = lower_t
    for upper_t, lower_t in zip(u_d_r, l_d_r):
        att_y[upper_t] = lower_t
    upper_items = left_sig + [right_half.counterpart(x) for x in left_sig]
    lower_half = image(
        "lower_half",
        upper_items,
        kind = "mirror_y",
        attach = att_y,
        about = (u_g_l[0], l_g_l[0]),
    )
    return interface(
        exports = [
            expose(
                net("vss"),
                sites = {
                    "left": run(vl_hi),
                    "right": run(right_half.counterpart(vl_hi)),
                },
            ),
            expose(net(g1l), ug_segs[0]),
            expose(net(d1l), ud_segs[0]),
            expose(net(g1r), right_half.counterpart(ug_segs[0])),
            expose(net(d1r), right_half.counterpart(ud_segs[0])),
            expose(net(g2l), lower_half.counterpart(ug_segs[0])),
            expose(net(d2l), lower_half.counterpart(ud_segs[0])),
            expose(net(g2r), lower_half.counterpart(right_half.counterpart(ug_segs[0]))),
            expose(net(d2r), lower_half.counterpart(right_half.counterpart(ud_segs[0]))),
        ],
    )

def stage_one():
    """Tall quad: M1 | M2 over tie over M3 | M4 with 10 um inner gaps."""
    return _quad("M1", "M2", "M3", "M4", "inp1", "inn1", "outn1", "outp1", "inp2", "inn2", "outn2", "outp2", 10000)

def stage_two():
    """Shorter quad: M5 | M6 over tie over M7 | M8 with 3 um inner gaps."""
    return _quad("M5", "M6", "M7", "M8", "inp3", "inn3", "outn3", "outp3", "inp4", "inn4", "outn4", "outp4", 3000)

def layout():
    """Three frames aligned at the subcells' horizontal axes and the bias ground rail.

    Returns:
      The authored physical interface.
    """
    stage_a = cell("stage_a", subcell(stage_one))
    left = frame(
        "left",
        [stage_a],
        mirrored_fill = True,
        axis = stage_a,
    )
    stage_b = cell("stage_b", subcell(stage_two))
    right = frame(
        "right",
        [stage_b],
        mirrored_fill = True,
        axis = stage_b,
    )
    bias_row = row("bias_row", "M9", sd = "down")
    ground_c = rail("ground_c", net("vss"))
    bias = frame(
        "bias",
        [
            bias_row,
            ground_c,
        ],
    )
    place_rows(
        [left, right, bias],
        gaps = [
            least_gap(left, right, 6000),
            least_gap(right, bias, 6000),
        ],
        align = (stage_a, stage_b, ground_c),
    )

    # Pass all signal pins through from stage_a and stage_b.
    ports = [
        expose(port(signal), contacts(stage_a, net(signal))[0])
        for signal in ("inp1", "inn1", "inp2", "inn2", "outn1", "outp1", "outn2", "outp2")
    ] + [
        expose(port(signal), contacts(stage_b, net(signal))[0])
        for signal in ("inp3", "inn3", "inp4", "inn4", "outn3", "outp3", "outn4", "outp4")
    ]

    # Connect bias diode transistor M9 and export bias pin.
    b_track = collect("bias.tr", contacts(bias_row, net("bias")), layer = "m2", side = "up")
    b_col_via = land("bias.col.via", b_track, top = "m3")
    g_reach = access("bias.g", gate(bias_row, net("bias"))[0], layer = "m3", side = "up")
    segment("bias.gd", b_col_via, g_reach.landing, layer = "m3", direction = "up")
    b_col = segment(
        "bias.col",
        g_reach.landing,
        boundary("bias.top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )
    ports.append(expose(port("bias"), b_col))
    for k, s in enumerate(contacts(bias_row, net("vss"))):
        p = route_point("bs%d" % k, source = "ground_c.rail")
        segment("bs%d.run" % k, p, s, layer = "m1", direction = "up")

    # Connect stage_a, stage_b, and bias vss on m4 above each subcell + m2 strap to ground_c.
    cols = []
    for tag, stage in (("a", stage_a), ("b", stage_b)):
        v_pins = contacts(stage, net("vss"))
        v_lands = [land(tag + "_vt%d" % k, p, top = "m4") for k, p in enumerate(v_pins)]
        c_top = via(tag + "_ct", bottom = "m3", top = "m4")
        c_mid = via(tag + "_cm", bottom = "m2", top = "m3")
        t_nodes = v_lands + [c_top]
        for k in range(len(t_nodes) - 1):
            segment(tag + "_tr_top%d" % k, t_nodes[k], t_nodes[k + 1], layer = "m4", direction = "right")
        left_to_right(bound(stage), c_top, name = tag + ".vss_right")
        segment(tag + "_col", c_mid, c_top, layer = "m3", direction = "up")
        cols.append(c_mid)
    gnd_via = via("gnd.m2", bottom = "m1", top = "m2")
    segment(
        "gnd.stub",
        route_point("gnd.left", source = "ground_c.rail"),
        gnd_via,
        layer = "m1",
        direction = "left",
        continues = True,
    )
    segment("vss.ab", cols[0], cols[1], layer = "m2", direction = "right")
    segment("vss.bc", cols[1], gnd_via, layer = "m2", direction = "right")
    vss_out = segment(
        "vss.out",
        route_point("vss.right", source = "ground_c.rail"),
        boundary("vss.edge", layer = "m1", side = "right"),
        layer = "m1",
        direction = "right",
        continues = True,
    )
    ports.append(expose(port("vss"), vss_out))
    return interface(exports = ports)
