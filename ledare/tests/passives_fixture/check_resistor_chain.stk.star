# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Three resistors R0 R1 R2 chained on m1 (R1 flipped), endpoints and body exported."""

def layout():
    """Place R0 R1 R2 (R1 flipped), join n1 and n2 on m1, and export ports.

    Returns:
      The authored physical interface.
    """
    r = resistors("r", "R0 R1 R2", tap = "down", turned = [part("R1")])
    place_rows([r])
    n1 = contacts(r, net("n1"))
    n2 = contacts(r, net("n2"))
    segment("join_n1", n1[0], n1[1], layer = "m1", direction = "right")
    segment("join_n2", n2[0], n2[1], layer = "m1", direction = "right")
    return interface(
        exports = [
            expose(port("a"), contacts(r, net("a"))[0]),
            expose(port("b"), contacts(r, net("b"))[0]),
            expose(port("vss"), route_point("r_rail", source = "r.rail")),
        ],
    )
