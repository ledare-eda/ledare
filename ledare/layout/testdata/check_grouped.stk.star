# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""check_test's 1 : 2 current mirror as M2 M1 M2 over a tap of vss: M2's drains
collected on m2, M1 diode-connected to the gates, vss exported on its first strap."""

def layout():
    """Place M2 M1 M2 over its tap and draw the collector, straps and diode.

    Returns:
      The authored physical interface.
    """
    mirror = row("mirror", "M2 M1 M2", sd = "down")
    ground = rail("ground", "vss")
    place_rows([mirror, ground])
    iout = collect("mirror.iout.sd.collect", contacts(mirror, "iout"), layer = "m2", side = "down")
    vss_straps = []
    for k, pin in enumerate(contacts(mirror, "vss")):
        g_rail = terminal("ground.rail.%d" % k, source = "ground.rail")
        name = "mirror.vss.sd.strap" if k == 0 else "mirror.vss.sd.strap.%d" % (k + 1)
        vss_straps.append(segment(name, pin, g_rail, layer = "m1", direction = "down"))
    diode = segment("mirror.iin.sd.diode", contacts(mirror, "iin")[0], gate(mirror, "iin")[0], layer = "m1", direction = "up")
    above(bound(mirror), iout.taps[0], name = "order.mirror.iout.sd.collect.via0.row.mirror")
    above(iout.taps[0], rail_bound(ground), name = "order.native.ground.rail.mirror.iout.sd.collect.via0")
    return interface(
        ports = [
            port("iout", iout.buses[0]),
            port("vss", vss_straps[0]),
            port("iin", diode),
        ],
    )
