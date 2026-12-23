# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""check_test's four transistors M1..M4 in separate rows with three taps joined by
column S: single-contact gates and drains exported on free-ended m2 stubs."""

def layout():
    """Place M1..M4 and the three s taps, join the taps on S, and export all pins.

    Returns:
      The authored physical interface.
    """
    top = rail("top", net("s"))
    m1 = row("m1", "M1", sd = "up")
    m2 = row("m2", "M2", sd = "down")
    mid = rail("mid", net("s"))
    m3 = row("m3", "M3", sd = "down")
    m4 = row("m4", "M4", sd = "down")
    bottom = rail("bottom", net("s"))
    place_rows([
        top,
        m1,
        m2,
        mid,
        m3,
        m4,
        bottom,
    ])
    m3_s = collect("m3.s.sd.collect", contacts(m3, net("s")), layer = "m2", side = "down")
    m3_d3 = collect("m3.d3.sd.collect", contacts(m3, net("d3")), layer = "m2", side = "down")
    m4_d4 = collect("m4.d4.sd.collect", contacts(m4, net("d4")), layer = "m2", side = "down")

    m1_d1 = access("m1.d1.sd.access", contacts(m1, net("d1"))[0], layer = "m2", side = "up")
    m1_g1 = access("m1.g1.gate.access", gate(m1, net("g1"))[0], layer = "m2", side = "down")
    m2_g2 = access("m2.g2.gate.access", gate(m2, net("g2"))[0], layer = "m2", side = "up")
    m2_d2 = access("m2.d2.sd.access", contacts(m2, net("d2"))[0], layer = "m2", side = "down")
    m3_g3 = access("m3.g3.gate.access", gate(m3, net("g3"))[0], layer = "m2", side = "up")
    m4_g4 = access("m4.g4.gate.access", gate(m4, net("g4"))[0], layer = "m2", side = "up")

    top_0 = route_point("top.rail.0", source = "top.rail")
    segment("m1.s.sd.strap", contacts(m1, net("s"))[0], top_0, layer = "m1", direction = "up")

    for k, contact in enumerate(contacts(m2, net("s"))):
        r = route_point("mid.rail.%d" % (k + 1), source = "mid.rail")
        name = "m2.s.sd.strap" if k == 0 else "m2.s.sd.strap.%d" % (k + 1)
        segment(name, contact, r, layer = "m1", direction = "down")

    for k, contact in enumerate(contacts(m4, net("s"))):
        r = route_point("bottom.rail.%d" % (k + 3), source = "bottom.rail")
        name = "m4.s.sd.strap" if k == 0 else "m4.s.sd.strap.%d" % (k + 1)
        segment(name, contact, r, layer = "m1", direction = "down")

    top_end = route_point("top.rail.right.end", source = "top.rail")
    top_land = via("top.landing", bottom = "m1", top = "m3")
    mid_end = route_point("mid.rail.right.end", source = "mid.rail")
    mid_land = via("mid.landing", bottom = "m1", top = "m3")
    bot_end = route_point("bottom.rail.right.end", source = "bottom.rail")
    bot_land = via("bottom.landing", bottom = "m1", top = "m3")
    via_s = via("via.S.m3+1", bottom = "m2", top = "m3")

    end_d1 = junction("end.C24.top+1", layer = "m2")
    end_g1 = junction("end.C23.m1+1", layer = "m2")
    end_g2 = junction("end.C31.m1+2", layer = "m2")
    end_d2 = junction("end.C24.m2+1", layer = "m2")
    end_g3 = junction("end.C23.mid+1", layer = "m2")
    end_g4 = junction("end.C23.m3+3", layer = "m2")
    bot_pin = route_point("bottom.rail.pin", source = "bottom.rail")

    segment("rail.top.right", top_end, top_land, layer = "m1", direction = "right", continues = True)
    segment("rail.mid.right", mid_end, mid_land, layer = "m1", direction = "right", continues = True)
    segment("rail.bottom.right", bot_end, bot_land, layer = "m1", direction = "right", continues = True)

    w_d1 = segment("wire.top+1.C21-C24", m1_d1.landing, end_d1, layer = "m2", direction = "right")
    w_g1 = segment("wire.m1+1.C20-C23", m1_g1.landing, end_g1, layer = "m2", direction = "right")
    w_g2 = segment("wire.m1+2.C28-C31", m2_g2.landing, end_g2, layer = "m2", direction = "right")
    w_d2 = segment("wire.m2+1.C21-C24", m2_d2.landing, end_d2, layer = "m2", direction = "right")
    w_g3 = segment("wire.mid+1.C20-C23", m3_g3.landing, end_g3, layer = "m2", direction = "right")
    w_m3s = segment("wire.m3+1.C31-S", m3_s.taps[1], via_s, layer = "m2", direction = "right")
    w_g4 = segment("wire.m3+3.C20-C23", m4_g4.landing, end_g4, layer = "m2", direction = "right")

    w_s_tm = segment("wire.S.top-mid", mid_land, top_land, layer = "m3", direction = "up")
    w_s_mm = segment("wire.S.mid-m3+1", via_s, mid_land, layer = "m3", direction = "up")
    w_s_mb = segment("wire.S.m3+1-bottom", bot_land, via_s, layer = "m3", direction = "up")

    top_to_bottom(mid_land, bot_land, layers = ["m1"], name = "order.bottom.landing.mid.landing")
    top_to_bottom(w_m3s, bot_land, layers = ["m2"], name = "order.bottom.landing.wire.m3+1.C31-S")
    top_to_bottom(rail_bound(top), m1_d1.landing, name = "order.m1.d1.sd.access.via.native.top.rail")
    top_to_bottom(bound(m1), m1_g1.landing, name = "order.m1.g1.gate.access.via.row.m1")
    top_to_bottom(bound(m2), m2_d2.landing, name = "order.m2.d2.sd.access.via.row.m2")
    top_to_bottom(bound(m1), m2_g2.landing, name = "order.m2.g2.gate.access.via.row.m1")
    top_to_bottom(m3_s.taps[0], m3_d3.taps[0], layers = ["m1", "m2"], name = "order.m3.d3.sd.collect.via0.m3.s.sd.collect.via0")
    top_to_bottom(rail_bound(mid), m3_g3.landing, name = "order.m3.g3.gate.access.via.native.mid.rail")
    top_to_bottom(bound(m4), m4_d4.taps[0], name = "order.m4.d4.sd.collect.via0.row.m4")
    top_to_bottom(m3_d3.taps[0], m4_g4.landing, layers = ["m1", "m2"], name = "order.m4.g4.gate.access.via.m3.d3.sd.collect.via0")
    top_to_bottom(m4_d4.taps[0], rail_bound(bottom), name = "order.native.bottom.rail.m4.d4.sd.collect.via0")
    top_to_bottom(m2_d2.landing, rail_bound(mid), name = "order.native.mid.rail.m2.d2.sd.access.via")
    top_to_bottom(m1_d1.landing, bound(m1), name = "order.row.m1.m1.d1.sd.access.via")
    top_to_bottom(w_d1, bound(m1), name = "order.row.m1.wire.top+1.C21-C24")
    top_to_bottom(m2_g2.landing, bound(m2), name = "order.row.m2.m2.g2.gate.access.via")
    top_to_bottom(w_g2, bound(m2), name = "order.row.m2.wire.m1+2.C28-C31")
    top_to_bottom(m3_g3.landing, bound(m3), name = "order.row.m3.m3.g3.gate.access.via")
    top_to_bottom(w_g3, bound(m3), name = "order.row.m3.wire.mid+1.C20-C23")
    top_to_bottom(m4_g4.landing, bound(m4), name = "order.row.m4.m4.g4.gate.access.via")
    top_to_bottom(w_g4, bound(m4), name = "order.row.m4.wire.m3+3.C20-C23")
    top_to_bottom(w_d2, bound(mid), name = "order.row.mid.wire.m2+1.C21-C24")
    top_to_bottom(bound(m3), via_s, name = "order.via.S.m3+1.row.m3")
    top_to_bottom(bound(m1), w_g1, name = "order.wire.m1+1.C20-C23.row.m1")
    top_to_bottom(bound(m1), w_g2, name = "order.wire.m1+2.C28-C31.row.m1")
    top_to_bottom(bound(m2), w_d2, name = "order.wire.m2+1.C21-C24.row.m2")
    top_to_bottom(m3_d3.taps[0], w_g4, layers = ["m2"], name = "order.wire.m3+3.C20-C23.m3.d3.sd.collect.via0")
    top_to_bottom(bound(mid), w_g3, name = "order.wire.mid+1.C20-C23.row.mid")
    top_to_bottom(bound(top), w_d1, name = "order.wire.top+1.C21-C24.row.top")

    left_to_right(bound(m1), w_s_tm, name = "order.row.m1.wire.S.top-mid")
    left_to_right(bound(m2), w_s_tm, name = "order.row.m2.wire.S.top-mid")
    left_to_right(bound(m3), w_s_mm, name = "order.row.m3.wire.S.mid-m3+1")
    left_to_right(bound(m4), w_s_mb, name = "order.row.m4.wire.S.m3+1-bottom")

    return interface(
        exports = [
            expose(port("d1"), w_d1),
            expose(port("g1"), w_g1),
            expose(port("g2"), w_g2),
            expose(port("d2"), w_d2),
            expose(port("g3"), w_g3),
            expose(port("d3"), m3_d3.buses[0]),
            expose(port("g4"), w_g4),
            expose(port("d4"), m4_d4.buses[0]),
            expose(port("s"), bot_pin),
        ],
    )
