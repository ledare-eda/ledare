# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""check_test's nfet (1 or 2 fingers): M1 over a tap of its source s, with
full-height m3 pin straps on G, D and S."""

def layout():
    """Place M1 over its tap and draw its m1/m2/m3 routes and full-height pins.

    Returns:
      The authored physical interface.
    """
    nmos = row("nmos", "M1", sd = "down")
    ground = rail("ground", net("s"))
    place_rows([nmos, ground])
    g_acc = access("nmos.g.gate.access", gate(nmos, net("g"))[0], layer = "m2", side = "up")
    d_acc = access("nmos.d.sd.access", contacts(nmos, net("d"))[0], layer = "m2", side = "down")
    for k, contact in enumerate(contacts(nmos, net("s"))):
        r = route_point("ground.rail.%d" % k, source = "ground.rail")
        name = "nmos.s.sd.strap" if k == 0 else "nmos.s.sd.strap.%d" % (k + 1)
        segment(name, contact, r, layer = "m1", direction = "down")
    g_end = route_point("ground.rail.right.end", source = "ground.rail")
    g_land = via("ground.landing", bottom = "m1", top = "m3")
    via_g = via("via.G.top+2", bottom = "m2", top = "m3")
    via_d = via("via.D.nmos+1", bottom = "m2", top = "m3")
    eg_t = boundary("edge.G.top", layer = "m3", side = "top")
    ed_t = boundary("edge.D.top", layer = "m3", side = "top")
    es_t = boundary("edge.S.top", layer = "m3", side = "top")
    eg_b = boundary("edge.G.bottom", layer = "m3", side = "bottom")
    ed_b = boundary("edge.D.bottom", layer = "m3", side = "bottom")
    es_b = boundary("edge.S.bottom", layer = "m3", side = "bottom")

    segment("rail.ground.right", g_end, g_land, layer = "m1", direction = "right", continues = True)
    segment("wire.top+2.G-G+5", via_g, g_acc.landing, layer = "m2", direction = "right")
    segment("wire.nmos+1.G+9-D", d_acc.landing, via_d, layer = "m2", direction = "right")
    wg_t = segment("wire.G.top-top+2", via_g, eg_t, layer = "m3", direction = "up")
    wd_t = segment("wire.D.top-nmos+1", via_d, ed_t, layer = "m3", direction = "up")
    ws_t = segment("wire.S.top-ground", g_land, es_t, layer = "m3", direction = "up")
    wg_b = segment("wire.G.top+2-bottom", eg_b, via_g, layer = "m3", direction = "up")
    wd_b = segment("wire.D.nmos+1-bottom", ed_b, via_d, layer = "m3", direction = "up")
    ws_b = segment("wire.S.ground-bottom", es_b, g_land, layer = "m3", direction = "up")

    top_to_bottom(via_d, bound(ground), name = "order.row.ground.via.D.nmos+1")
    top_to_bottom(via_g, bound(nmos), name = "order.row.nmos.via.G.top+2")
    top_to_bottom(bound(nmos), via_d, name = "order.via.D.nmos+1.row.nmos")

    left_to_right(bound(ground), wd_b, name = "order.row.ground.wire.D.nmos+1-bottom")
    left_to_right(bound(nmos), wd_t, name = "order.row.nmos.wire.D.top-nmos+1")
    left_to_right(wd_b, g_land, layers = ["m3"], name = "order.wire.D.nmos+1-bottom.ground.landing")
    left_to_right(wd_b, ws_b, layers = ["m3"], name = "order.wire.D.nmos+1-bottom.wire.S.ground-bottom")
    left_to_right(wd_b, ws_t, layers = ["m3"], name = "order.wire.D.nmos+1-bottom.wire.S.top-ground")
    left_to_right(wd_t, ws_t, layers = ["m3"], name = "order.wire.D.top-nmos+1.wire.S.top-ground")
    left_to_right(wg_b, via_d, layers = ["m3"], name = "order.wire.G.top+2-bottom.via.D.nmos+1")
    left_to_right(wg_b, wd_b, layers = ["m3"], name = "order.wire.G.top+2-bottom.wire.D.nmos+1-bottom")
    left_to_right(wg_b, wd_t, layers = ["m3"], name = "order.wire.G.top+2-bottom.wire.D.top-nmos+1")
    left_to_right(wg_t, wd_t, layers = ["m3"], name = "order.wire.G.top-top+2.wire.D.top-nmos+1")

    return interface(
        exports = [
            expose(port("g"), run(wg_t)),
            expose(port("d"), run(wd_t)),
            expose(port("s"), run(ws_t)),
        ],
    )
