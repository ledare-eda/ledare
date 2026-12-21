# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A MIM capacitor C of units, its legs down, above a small one, D, 10 um
below it, so that C's pin of vss, at its legs' feet, stands inside the
block: a block that check_plate_bridge_inner.stk.star places twice."""

def layout():
    """Place C's units over D and export every terminal."""
    place_rows(
        [capacitor_units("c", "C", legs = "down"), capacitors("d", "D", contacts = "right")],
        gaps = [least_gap("c", "d", 10000)],
    )
    return interface(
        ports = [
            port("b", contacts("c", "b")[0]),
            port("vss", contacts("c", "vss")[0]),
            port("p", contacts("d", "p")[0]),
            port("n", contacts("d", "n")[0]),
        ],
    )
