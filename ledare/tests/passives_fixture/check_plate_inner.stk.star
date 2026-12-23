# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A MIM capacitor C of units, its legs down, above a small one, D, 10 um
below it, so that C's pin of vss, at its legs' feet, stands inside the
block: a block that check_plate_bridge_inner.stk.star places twice."""

def layout():
    """Place C's units over D and export every terminal.

    Returns:
      The authored physical interface.
    """
    c = capacitor_units("c", "C", legs = "down")
    d = capacitors("d", "D", contacts = "right")
    place_rows(
        [c, d],
        gaps = [least_gap(c, d, 10000)],
    )
    return interface(
        exports = [
            expose(port("b"), contacts(c, net("b"))[0]),
            expose(port("vss"), contacts(c, net("vss"))[0]),
            expose(port("p"), contacts(d, net("p"))[0]),
            expose(port("n"), contacts(d, net("n"))[0]),
        ],
    )
