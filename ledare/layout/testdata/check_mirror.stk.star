# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""check_test's mirror: M1 and M2 over a tap of s, M1's drain x diode-connected
to the gates (no port on x), with y exported on a free-ended m2 stub."""

def layout():
    """Place M1 and M2 over their tap and draw the diode, source strap and y stub.

    Returns:
      The authored physical interface.
    """
    nmos = row("nmos", "M1 M2", sd = "down")
    ground = rail("ground", net("s"))
    place_rows([nmos, ground])
    y_acc = access("nmos.y.sd.access", contacts(nmos, net("y"))[0], layer = "m2", side = "down")
    x_joint = junction("nmos.x.sd.diode_joint", layer = "m1")
    segment("nmos.x.sd.diode", contacts(nmos, net("x"))[0], x_joint, layer = "m1", direction = "up")
    segment("nmos.x.sd.diode_bus", x_joint, gate(nmos, net("x"))[0], layer = "m1", direction = "right")
    g_rail = route_point("ground.rail.0", source = "ground.rail")
    s_strap = segment("nmos.s.sd.strap", contacts(nmos, net("s"))[0], g_rail, layer = "m1", direction = "down")
    y_end = junction("end.C29.nmos+1", layer = "m2")
    y_wire = segment("wire.nmos+1.C22-C29", y_acc.landing, y_end, layer = "m2", direction = "right")
    top_to_bottom(y_acc.landing, rail_bound(ground), name = "order.native.ground.rail.nmos.y.sd.access.via")
    top_to_bottom(bound(nmos), y_acc.landing, name = "order.nmos.y.sd.access.via.row.nmos")
    top_to_bottom(y_wire, bound(ground), name = "order.row.ground.wire.nmos+1.C22-C29")
    top_to_bottom(bound(nmos), y_wire, name = "order.wire.nmos+1.C22-C29.row.nmos")
    return interface(
        exports = [
            expose(port("y"), y_wire),
            expose(port("s"), s_strap),
        ],
    )
