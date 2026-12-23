# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""pinning_test's inverter (`inverter_case.ROUTING`): MP above MN between vdd
and vss taps, a and y pinned at the top edge, vdd and vss full-height straps."""

def layout():
    """Place vdd/MP/MN/vss rows and draw the inverter's m1-m3 routing.

    Returns:
      The authored physical interface.
    """
    vdd = rail("vdd", net("vdd"))
    pmos = row("pmos", "MP", sd = "up")
    nmos = row("nmos", "MN", sd = "down")
    place_rows([
        vdd,
        pmos,
        nmos,
        rail("vss", net("vss")),
    ])

    py_acc = access("pmos.y.sd.access", contacts(pmos, net("y"))[0], layer = "m3", side = "down")
    pa_acc = access("pmos.a.gate.access", gate(pmos, net("a"))[0], layer = "m2", side = "down")
    ny_acc = access("nmos.y.sd.access", contacts(nmos, net("y"))[0], layer = "m3", side = "down")

    vdd_r = route_point("vdd.rail.0", source = "vdd.rail")
    vss_r = route_point("vss.rail.1", source = "vss.rail")
    segment("pmos.vdd.sd.strap", contacts(pmos, net("vdd"))[0], vdd_r, layer = "m1", direction = "up")
    segment("nmos.vss.sd.strap", contacts(nmos, net("vss"))[0], vss_r, layer = "m1", direction = "down")

    vdd_end = route_point("vdd.rail.left.end", source = "vdd.rail")
    vdd_land = via("vdd.landing", bottom = "m1", top = "m3")
    vss_end = route_point("vss.rail.right.end", source = "vss.rail")
    vss_land = via("vss.landing", bottom = "m1", top = "m3")
    na_gate = gate(nmos, net("a"))[0]
    via_a = via("via.A.pmos+4", bottom = "m2", top = "m3")

    ea_t = boundary("edge.A.top", layer = "m3", side = "top")
    ev_t = boundary("edge.V.top", layer = "m3", side = "top")
    ey_t = boundary("edge.Y.top", layer = "m3", side = "top")
    ew_t = boundary("edge.W.top", layer = "m3", side = "top")
    ev_b = boundary("edge.V.bottom", layer = "m3", side = "bottom")
    ew_b = boundary("edge.W.bottom", layer = "m3", side = "bottom")

    segment("rail.vdd.left", vdd_end, vdd_land, layer = "m1", direction = "left", continues = True)
    segment("rail.vss.right", vss_end, vss_land, layer = "m1", direction = "right", continues = True)
    segment("nmos.a.gate.stub", na_gate, pa_acc.landing, layer = "m1", direction = "up")
    segment("wire.pmos+4.A-V+4", via_a, pa_acc.landing, layer = "m2", direction = "right")

    wa_t = segment("wire.A.top-pmos+4", via_a, ea_t, layer = "m3", direction = "up")
    wv_t = segment("wire.V.top-vdd", vdd_land, ev_t, layer = "m3", direction = "up")
    wy_t = segment("wire.Y.top-pmos+1", py_acc.landing, ey_t, layer = "m3", direction = "up")
    ww_t = segment("wire.W.top-vss", vss_land, ew_t, layer = "m3", direction = "up")
    wv_b = segment("wire.V.vdd-bottom", ev_b, vdd_land, layer = "m3", direction = "up")
    wy_m = segment("wire.Y.pmos+1-nmos+1", ny_acc.landing, py_acc.landing, layer = "m3", direction = "up")
    ww_b = segment("wire.W.vss-bottom", ew_b, vss_land, layer = "m3", direction = "up")

    top_to_bottom(bound(pmos), ny_acc.landing, name = "order.nmos.y.sd.access.via.row.pmos")
    top_to_bottom(rail_bound(vdd), py_acc.landing, name = "order.pmos.y.sd.access.via.native.vdd.rail")
    top_to_bottom(via_a, bound(nmos), name = "order.row.nmos.via.A.pmos+4")
    top_to_bottom(vdd_land, bound(pmos), name = "order.row.pmos.vdd.landing")
    top_to_bottom(bound(pmos), via_a, name = "order.via.A.pmos+4.row.pmos")
    top_to_bottom(bound(nmos), vss_land, name = "order.vss.landing.row.nmos")

    left_to_right(wa_t, vdd_land, layers = ["m3"], name = "order.wire.A.top-pmos+4.vdd.landing")
    left_to_right(wa_t, wv_t, layers = ["m3"], name = "order.wire.A.top-pmos+4.wire.V.top-vdd")
    left_to_right(wa_t, wv_b, layers = ["m3"], name = "order.wire.A.top-pmos+4.wire.V.vdd-bottom")
    left_to_right(wv_t, wy_t, layers = ["m3"], name = "order.wire.V.top-vdd.wire.Y.top-pmos+1")
    left_to_right(wv_b, ny_acc.landing, layers = ["m3"], name = "order.wire.V.vdd-bottom.nmos.y.sd.access.via")
    left_to_right(wv_b, py_acc.landing, layers = ["m3"], name = "order.wire.V.vdd-bottom.pmos.y.sd.access.via")
    left_to_right(wv_b, vss_land, layers = ["m3"], name = "order.wire.V.vdd-bottom.vss.landing")
    left_to_right(wv_b, ww_t, layers = ["m3"], name = "order.wire.V.vdd-bottom.wire.W.top-vss")
    left_to_right(wv_b, ww_b, layers = ["m3"], name = "order.wire.V.vdd-bottom.wire.W.vss-bottom")
    left_to_right(wv_b, wy_m, layers = ["m3"], name = "order.wire.V.vdd-bottom.wire.Y.pmos+1-nmos+1")
    left_to_right(wv_b, wy_t, layers = ["m3"], name = "order.wire.V.vdd-bottom.wire.Y.top-pmos+1")
    left_to_right(wy_m, ww_t, layers = ["m3"], name = "order.wire.Y.pmos+1-nmos+1.wire.W.top-vss")
    left_to_right(wy_t, ww_t, layers = ["m3"], name = "order.wire.Y.top-pmos+1.wire.W.top-vss")

    return interface(
        exports = [
            expose(port("a"), wa_t),
            expose(port("vdd"), run(wv_t)),
            expose(port("y"), wy_t),
            expose(port("vss"), run(ww_t)),
        ],
    )
