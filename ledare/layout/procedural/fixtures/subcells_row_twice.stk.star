# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of cells whose list holds one call twice, written two ways that
bind alike: refused at the row.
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
    """The units' row, R0's call twice."""
    place_rows([cells("units", [subcell(unit, 0, "vdd", "bias"), subcell(unit, i = 0, a = "vdd", b = "bias")])])
