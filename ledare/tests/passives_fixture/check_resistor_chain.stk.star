# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Three resistors R0 R1 R2 chained on m1 (R1 flipped), endpoints and body exported."""

def layout():
    """Place R0 R1 R2 (R1 flipped), join n1 and n2 on m1, and export ports.

    Returns:
      The authored physical interface.
    """
    r = resistors("r", "R0 R1 R2", tap = "down", turned = ["R1"])
    place_rows([r])
    n1 = contacts(r, "n1")
    n2 = contacts(r, "n2")
    segment("join_n1", n1[0], n1[1], layer = "m1", direction = "right")
    segment("join_n2", n2[0], n2[1], layer = "m1", direction = "right")
    return interface(
        ports = [
            port("a", contacts(r, "a")[0]),
            port("b", contacts(r, "b")[0]),
            port("vss", terminal("r_rail", source = "r.rail")),
        ],
    )
