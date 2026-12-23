# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""check_test's stage: M1 and M2 over a tap of s, M1's drain x strapped to M2's
gate by column X over the row, with full-height m3 pin straps on G, Y and S."""

def layout():
    """Place M1 and M2 over their tap and draw x and the G/Y/S pin straps.

    Returns:
      The authored physical interface.
    """
    nmos = row("nmos", "M1 M2", sd = "down")
    ground = rail("ground", net("s"))
    place_rows([nmos, ground])
    g_acc = access("nmos.g.gate.access", gate(nmos, net("g"))[0], layer = "m2", side = "up")
    xg_acc = access("nmos.x.gate.access", gate(nmos, net("x"))[0], layer = "m3", side = "up")
    xs_acc = access("nmos.x.sd.access", contacts(nmos, net("x"))[0], layer = "m2", side = "down")
    ys_acc = access("nmos.y.sd.access", contacts(nmos, net("y"))[0], layer = "m2", side = "down")
    g_rail = route_point("ground.rail.0", source = "ground.rail")
    segment("nmos.s.sd.strap", contacts(nmos, net("s"))[0], g_rail, layer = "m1", direction = "down")
    g_end = route_point("ground.rail.right.end", source = "ground.rail")
    g_land = via("ground.landing", bottom = "m1", top = "m3")
    via_g = via("via.G.top+2", bottom = "m2", top = "m3")
    via_x = via("via.X.nmos+1", bottom = "m2", top = "m3")
    via_y = via("via.Y.nmos+2", bottom = "m2", top = "m3")
    eg_t = boundary("edge.G.top", layer = "m3", side = "top")
    ey_t = boundary("edge.Y.top", layer = "m3", side = "top")
    es_t = boundary("edge.S.top", layer = "m3", side = "top")
    eg_b = boundary("edge.G.bottom", layer = "m3", side = "bottom")
    ey_b = boundary("edge.Y.bottom", layer = "m3", side = "bottom")
    es_b = boundary("edge.S.bottom", layer = "m3", side = "bottom")

    segment("rail.ground.right", g_end, g_land, layer = "m1", direction = "right", continues = True)
    segment("wire.top+2.G-G+5", via_g, g_acc.landing, layer = "m2", direction = "right")
    segment("wire.nmos+1.G+9-X", xs_acc.landing, via_x, layer = "m2", direction = "right")
    segment("wire.nmos+2.X+8-Y", ys_acc.landing, via_y, layer = "m2", direction = "right")
    wg_t = segment("wire.G.top-top+2", via_g, eg_t, layer = "m3", direction = "up")
    wy_t = segment("wire.Y.top-nmos+2", via_y, ey_t, layer = "m3", direction = "up")
    ws_t = segment("wire.S.top-ground", g_land, es_t, layer = "m3", direction = "up")
    wg_b = segment("wire.G.top+2-bottom", eg_b, via_g, layer = "m3", direction = "up")
    wx = segment("wire.X.top+2-nmos+1", via_x, xg_acc.landing, layer = "m3", direction = "up")
    wy_b = segment("wire.Y.nmos+2-bottom", ey_b, via_y, layer = "m3", direction = "up")
    ws_b = segment("wire.S.ground-bottom", es_b, g_land, layer = "m3", direction = "up")

    top_to_bottom(via_y, bound(ground), name = "order.row.ground.via.Y.nmos+2")
    top_to_bottom(xg_acc.landing, bound(nmos), name = "order.row.nmos.nmos.x.gate.access.via")
    top_to_bottom(via_g, bound(nmos), name = "order.row.nmos.via.G.top+2")
    top_to_bottom(bound(nmos), via_x, name = "order.via.X.nmos+1.row.nmos")
    top_to_bottom(bound(nmos), via_y, name = "order.via.Y.nmos+2.row.nmos")

    left_to_right(bound(ground), wy_b, name = "order.row.ground.wire.Y.nmos+2-bottom")
    left_to_right(bound(nmos), wy_t, name = "order.row.nmos.wire.Y.top-nmos+2")
    left_to_right(wg_b, xg_acc.landing, layers = ["m3"], name = "order.wire.G.top+2-bottom.nmos.x.gate.access.via")
    left_to_right(wg_b, via_x, layers = ["m3"], name = "order.wire.G.top+2-bottom.via.X.nmos+1")
    left_to_right(wg_b, via_y, layers = ["m3"], name = "order.wire.G.top+2-bottom.via.Y.nmos+2")
    left_to_right(wg_b, wx, layers = ["m3"], name = "order.wire.G.top+2-bottom.wire.X.top+2-nmos+1")
    left_to_right(wg_b, wy_b, layers = ["m3"], name = "order.wire.G.top+2-bottom.wire.Y.nmos+2-bottom")
    left_to_right(wg_t, wy_t, layers = ["m3"], name = "order.wire.G.top-top+2.wire.Y.top-nmos+2")
    left_to_right(wx, wy_t, layers = ["m3"], name = "order.wire.X.top+2-nmos+1.wire.Y.top-nmos+2")
    left_to_right(wy_b, g_land, layers = ["m3"], name = "order.wire.Y.nmos+2-bottom.ground.landing")
    left_to_right(wy_b, ws_b, layers = ["m3"], name = "order.wire.Y.nmos+2-bottom.wire.S.ground-bottom")
    left_to_right(wy_b, ws_t, layers = ["m3"], name = "order.wire.Y.nmos+2-bottom.wire.S.top-ground")
    left_to_right(wy_t, ws_t, layers = ["m3"], name = "order.wire.Y.top-nmos+2.wire.S.top-ground")

    return interface(
        exports = [
            expose(port("g"), run(wg_t)),
            expose(port("y"), run(wy_t)),
            expose(port("s"), run(ws_t)),
        ],
    )
