# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""check_test's mirrored pair M1 | M2 over a tap of its bulk b: sources collected
on m2, each gate and drain fed to an m3 pin column at the top edge under mirror_x."""

def layout():
    """Place M1 | M2 over its tap and draw symmetric drain/gate columns and source bus.

    Returns:
      The authored physical interface.
    """
    pair = row("pair", "M1 | M2", sd = "down")
    b = rail("b", net("b"))
    place_rows([pair, b])
    s_col = collect("pair.s.sd.collect", contacts(pair, net("s")), layer = "m2", side = "down")
    g1_acc = access("pair.g1.gate.access", gate(pair, net("g1"))[0], layer = "m2", side = "up")
    g2_acc = access("pair.g2.gate.access", gate(pair, net("g2"))[0], layer = "m2", side = "up")
    d1_pin = contacts(pair, net("d1"))[0]
    d2_pin = contacts(pair, net("d2"))[0]
    d1_acc = access("pair.d1.sd.access", d1_pin, layer = "m2", side = "down")
    d2_acc = access("pair.d2.sd.access", d2_pin, layer = "m2", side = "down")

    via_g = via("via.G.L3", bottom = "m2", top = "m3")
    via_h = via("via.H.L3", bottom = "m2", top = "m3")
    via_d = via("via.D.pair+2", bottom = "m2", top = "m3")
    via_e = via("via.E.pair+2", bottom = "m2", top = "m3")
    ed = boundary("edge.D.top", layer = "m3", side = "top")
    eg = boundary("edge.G.top", layer = "m3", side = "top")
    eh = boundary("edge.H.top", layer = "m3", side = "top")
    ee = boundary("edge.E.top", layer = "m3", side = "top")
    b_pin = route_point("b.rail.pin", source = "b.rail")

    segment("wire.L3.G-G+9", via_g, g1_acc.landing, layer = "m2", direction = "right")
    segment("wire.L3.G+31-H", g2_acc.landing, via_h, layer = "m2", direction = "right")
    w_d1 = segment("wire.pair+2.D-G+9", via_d, d1_acc.landing, layer = "m2", direction = "right")
    w_d2 = segment("wire.pair+2.G+31-E", d2_acc.landing, via_e, layer = "m2", direction = "right")
    c_d = segment("wire.D.L1-pair+2", via_d, ed, layer = "m3", direction = "up")
    c_g = segment("wire.G.L1-L3", via_g, eg, layer = "m3", direction = "up")
    c_h = segment("wire.H.L1-L3", via_h, eh, layer = "m3", direction = "up")
    c_e = segment("wire.E.L1-pair+2", via_e, ee, layer = "m3", direction = "up")

    top_to_bottom(s_col.taps[0], d1_acc.landing, layers = ["m1", "m2"], name = "order.pair.d1.sd.access.via.pair.s.sd.collect.via0")
    top_to_bottom(s_col.taps[0], d2_acc.landing, layers = ["m1", "m2"], name = "order.pair.d2.sd.access.via.pair.s.sd.collect.via0")
    top_to_bottom(bound(pair), s_col.taps[0], name = "order.pair.s.sd.collect.via0.row.pair")
    top_to_bottom(via_d, bound(b), name = "order.row.b.via.D.pair+2")
    top_to_bottom(via_e, bound(b), name = "order.row.b.via.E.pair+2")
    top_to_bottom(via_g, bound(pair), name = "order.row.pair.via.G.L3")
    top_to_bottom(via_h, bound(pair), name = "order.row.pair.via.H.L3")
    top_to_bottom(s_col.taps[0], w_d1, layers = ["m2"], name = "order.wire.pair+2.D-G+9.pair.s.sd.collect.via0")
    top_to_bottom(s_col.taps[0], w_d2, layers = ["m2"], name = "order.wire.pair+2.G+31-E.pair.s.sd.collect.via0")

    left_to_right(bound(pair), c_e, name = "order.row.pair.wire.E.L1-pair+2")
    left_to_right(c_d, bound(pair), name = "order.wire.D.L1-pair+2.row.pair")
    left_to_right(c_d, via_e, layers = ["m3"], name = "order.wire.D.L1-pair+2.via.E.pair+2")
    left_to_right(c_d, via_g, layers = ["m3"], name = "order.wire.D.L1-pair+2.via.G.L3")
    left_to_right(c_d, c_e, layers = ["m3"], name = "order.wire.D.L1-pair+2.wire.E.L1-pair+2")
    left_to_right(c_d, c_g, layers = ["m3"], name = "order.wire.D.L1-pair+2.wire.G.L1-L3")
    left_to_right(c_g, via_h, layers = ["m3"], name = "order.wire.G.L1-L3.via.H.L3")
    left_to_right(c_g, c_h, layers = ["m3"], name = "order.wire.G.L1-L3.wire.H.L1-L3")
    left_to_right(c_h, c_e, layers = ["m3"], name = "order.wire.H.L1-L3.wire.E.L1-pair+2")

    correspondence(
        "check.mirror_x.0",
        [
            (ed, ee),
            (eg, eh),
            (via_g, via_h),
            (g1_acc.landing, g2_acc.landing),
            (via_d, via_e),
            (d1_acc.landing, d2_acc.landing),
        ],
        kind = "mirror_x",
        about = (d1_pin, d2_pin),
    )

    return interface(
        exports = [
            expose(port("d1"), c_d),
            expose(port("g1"), c_g),
            expose(port("g2"), c_h),
            expose(port("d2"), c_e),
            expose(port("s"), s_col.buses[0]),
            expose(port("b"), b_pin),
        ],
    )
