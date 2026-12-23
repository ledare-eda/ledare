# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's fixture of a script's row of a diode, drawn through the
build's actions: D0, an N+ diode from vss to bias, its contact on bias
landed up to m3 and taken to the cell's top edge, the block's bias pin, and
its tap's rail, its anode's, its body, the block's vss pin."""

def layout():
    """The row of the diode, its contact's column up to the top edge and its rail, the pins.

    Returns:
      The authored physical interface.
    """
    guard = diodes("guard", "D0")
    place_rows([guard])

    [cathode] = contacts(guard, net("bias"))
    up = via("bias_up", bottom = "m1", top = "m3", at = cathode)
    rise = segment(
        "bias_rise",
        up,
        boundary("bias_top", layer = "m3", side = "top"),
        layer = "m3",
        direction = "up",
    )
    return interface(
        exports = [
            expose(port("bias"), rise),
            expose(port("vss"), route_point("guard_pin", source = "guard.rail")),
        ],
    )
