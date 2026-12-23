# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A MIM capacitor C alone, its contacts its pins, a block that
check_plate_wire.stk.star places."""

def layout():
    """Place C with contacts on the right and export both terminals."""
    c = capacitors("c", "C", contacts = "right")
    place_rows([c])
    return interface(
        exports = [
            expose(port("b"), contacts(c, net("b"))[0]),
            expose(port("vss"), contacts(c, net("vss"))[0]),
        ],
    )
