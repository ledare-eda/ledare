# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two frames of rows side by side, as Stick's frames_mirror_y.stk places
its frames: an NMOS over its ground tap on the left, and a PMOS under its
supply tap on the right, at least 400 nm apart and aligned at their
bottoms; each tap's rail its net's pin, and each gate reached on m3 and
run to the edge beyond its row, its port's pin."""

def _gate(row, signal, side, edge):
    """`row`'s gate strap of `signal`, reached on m3 on `side` and run to `edge`.

    Args:
      row: the row.
      signal: the gate's net, a port.
      side: the side that its escape leaves it on.
      edge: the cell's edge that its column runs to.
    """
    [strap] = gate(row, net(signal))
    reach = access(signal + "_reach", strap, layer = "m3", side = side)
    column = segment(
        signal + "_column",
        reach.landing,
        boundary(signal + "_edge", layer = "m3", side = edge),
        layer = "m3",
        direction = side,
    )
    return expose(port(signal), column)

def layout():
    """The two frames, the taps' pins and the gates' columns.

    Returns:
      The checked physical interface.
    """
    n_row = row("n", "M1", sd = "up")
    left = frame("left", [n_row, rail("ground", net("vss"))])
    p_row = row("p", "M2", sd = "down")
    right = frame("right", [rail("supply", net("vdd")), p_row])
    place_rows([left, right], gaps = [least_gap(left, right, 400)], align = "bottom")
    ground_pin = route_point("ground_pin", source = "ground.rail")
    supply_pin = route_point("supply_pin", source = "supply.rail")
    return interface(
        exports = [
            expose(port("vss"), ground_pin),
            expose(port("vdd"), supply_pin),
            _gate(n_row, "n_g", "down", "bottom"),
            _gate(p_row, "p_g", "up", "top"),
        ],
    )
