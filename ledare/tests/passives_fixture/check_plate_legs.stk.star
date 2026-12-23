# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A MIM capacitor C of units, its legs down, its contacts its pins, a block
that check_plate_bridge.stk.star places twice."""

def layout():
    """Place C's units with their legs down and export both terminals."""
    c = capacitor_units("c", "C", legs = "down")
    place_rows([c])
    return interface(
        exports = [
            expose(port("b"), contacts(c, net("b"))[0]),
            expose(port("vss"), contacts(c, net("vss"))[0]),
        ],
    )
