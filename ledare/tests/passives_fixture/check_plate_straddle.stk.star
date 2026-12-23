# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""check_plate_cap.stk.star's capacitor placed as a block, and a parent's
wire of n on m2 from its left edge to its right, at the height that the
parameters state for n's pin, across the capacitor's top plate, which
sky130A's capm.10 refuses to straddle any m2, whatever its net."""

def layout():
    """Place the capacitor and run n across it on m2.

    Returns:
      The authored physical interface.
    """
    child = cell("child", part("X1"))
    place_rows([child])
    left = boundary("left", layer = "m2", side = "left")
    right = boundary("right", layer = "m2", side = "right")
    across = segment("across", left, right, layer = "m2", direction = "right")
    statement(line_at(midline(across), y = p().pin_y))
    return interface(
        exports = [
            expose(port("b"), contacts(child, net("b"))[0]),
            expose(port("vss"), contacts(child, net("vss"))[0]),
            expose(port("n"), across),
        ],
    )
