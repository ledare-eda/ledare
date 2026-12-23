# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An image under half_turn of a collector whose spine rises to m3 from
its middle contact, the loads' vdd sources attached to the pair's tail
sources: the copy's accesses leave down, each enveloped by the copy's
vias, its spine at the middle contact's image, still to m3; and the
first access's escape exported."""

def layout():
    loads_row = row("loads", "M3 M4", sd = "down")
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        loads_row,
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    loads = contacts(loads_row, net("vdd"))
    tails = contacts(pair, net("tail"))
    route = collect("route", loads, layer = "m2", side = "up", spine = loads[1], spine_layer = "m3")
    image(
        "other",
        [route],
        kind = "half_turn",
        attach = {loads[0]: tails[0], loads[1]: tails[1], loads[2]: tails[2]},
        about = (loads[0], tails[0]),
    )
    return interface(exports = [expose(port("vdd"), route.accesses[0].escape)])
