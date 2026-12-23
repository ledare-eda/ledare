# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""check_plate_cap.stk.star's capacitor placed as a block, and a parent's
wire of vss, the bottom plate's net, on m3 from the left edge, at the height
that the parameters state for vss's pin, to a via up to m5 over the
capacitor's contact of vss, which it joins through m5 and m4: a piece of m3
apart from the plate, of the plate's net, which sky130A's capm.2b_a holds
1.2 um from the plate whatever its net."""

def layout():
    """Place the capacitor and route vss to the left edge on m3.

    Returns:
      The authored physical interface.
    """
    child = cell("child", part("X1"))
    place_rows([child])
    bottom = contacts(child, net("vss"))[0]
    landed = via("landed", bottom = "m4", top = "m5")
    segment("first", bottom, landed, layer = "m4", direction = "right")
    rise = via("rise", bottom = "m3", top = "m5")
    segment("feed", landed, rise, layer = "m5", direction = "up")
    left = boundary("left", layer = "m3", side = "left")
    incoming = segment("incoming", left, rise, layer = "m3", direction = "right")
    statement(line_at(midline(incoming), y = p().pin_y))
    return interface(
        exports = [
            expose(port("b"), contacts(child, net("b"))[0]),
            expose(port("vss"), incoming),
        ],
    )
