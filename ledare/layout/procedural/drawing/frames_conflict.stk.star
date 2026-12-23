# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""frames.stk.star's frames, each declared by a function of the script's,
and the PMOS's row ordered left of the NMOS's, which the frames' order
contradicts: a conflict whose records carry the right frame's offset,
which the report places at its `frame`'s call and its caller."""

def _frame(name, rows):
    """The frame `name` of `rows`.

    Args:
      name: the frame's name.
      rows: its rows, from the top down.

    Returns:
      The frame.
    """
    return frame(name, rows)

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
    """The two frames, the taps' pins, the gates' columns and the order.

    Returns:
      The checked physical interface.
    """
    n = row("n", "M1", sd = "up")
    left = _frame("left", [n, rail("ground", net("vss"))])
    p_row = row("p", "M2", sd = "down")
    right = _frame("right", [rail("supply", net("vdd")), p_row])
    place_rows([left, right], gaps = [least_gap(left, right, 400)], align = "bottom")
    ground_pin = route_point("ground_pin", source = "ground.rail")
    supply_pin = route_point("supply_pin", source = "supply.rail")
    n_g = _gate(n, "n_g", "down", "bottom")
    p_g = _gate(p_row, "p_g", "up", "top")
    left_to_right(bound(p_row), bound(n), name = "reverse")
    return interface(
        exports = [
            expose(port("vss"), ground_pin),
            expose(port("vdd"), supply_pin),
            n_g,
            p_g,
        ],
    )
