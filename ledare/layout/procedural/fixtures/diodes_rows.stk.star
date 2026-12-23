# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of the diode D0, an N+ diode from vss to bias, routed: its
cathode's terminal, its contact on bias, landed up to m3 and taken to the
cell's top edge, and its tap's rail, its anode's, its body, each exported."""

def layout():
    guard = diodes("guard", "D0")
    place_rows([guard])

    [cathode] = contacts(guard, net("bias"))
    up = via("bias_up", bottom = "m1", top = "m3", at = cathode)
    rise = segment(
        "bias_rise",
        up,
        boundary("bias_edge", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )
    return interface(
        exports = [
            expose(port("bias"), rise),
            expose(port("vss"), route_point("guard_pin", source = "guard.rail")),
        ],
    )
