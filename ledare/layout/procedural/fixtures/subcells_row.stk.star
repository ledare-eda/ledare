# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The bias divider's resistors drawn apart by three calls of one function,
`unit(i, a, b)`, side by side in one row of cells, the middle one
mirrored: a subcell without an axis of its own, which draws no member of a
pair, stands among other cells of its row.
"""

def unit(i, a, b):
    """R<i> alone, its terminals and its row's rail, of its body, its pins.

    Args:
      i: the resistor's index.
      a: the net of its terminal `a`.
      b: the net of its terminal `b`.
    """
    name = "R%d" % i
    place_rows([resistors("r", name, tap = "down")])
    ta = route_point("a", source = "r.%s.a" % name)
    tb = route_point("b", source = "r.%s.b" % name)
    body = route_point("body", source = "r.rail")
    if b == "vss":
        ports = [expose(net(a), ta), expose(net("vss"), sites = {"b": tb, "body": body})]
    else:
        ports = [expose(net(a), ta), expose(net(b), tb), expose(net("vss"), body)]
    return interface(exports = ports)

def layout():
    """The block's rows, the units' row of cells among them."""
    middle = subcell(unit, 1, "bias", "vss")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        cells(
            "units",
            [subcell(unit, 0, "vdd", "bias"), middle, subcell(unit, 2, "bias", "vss")],
            mirrored = [middle],
        ),
        capacitors("cap", "C0", contacts = "left"),
    ])
