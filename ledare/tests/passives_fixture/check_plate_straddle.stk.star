# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""check_plate_cap.stk.star's capacitor placed as a block, and a parent's
wire of n on m2 from its left edge to its right, at the height that the
parameters state for n's pin, across the capacitor's top plate, which
sky130A's capm.10 refuses to straddle any m2, whatever its net."""

def layout():
    """Place the capacitor and run n across it on m2."""
    place_rows([cells("child", "X1")])
    export("b", contacts("child", "b")[0])
    export("vss", contacts("child", "vss")[0])
    left = boundary("left", layer = "m2", side = "left")
    right = boundary("right", layer = "m2", side = "right")
    export("n", segment("across", left, right, layer = "m2", direction = "right"))
    pins_at(p().pins)
