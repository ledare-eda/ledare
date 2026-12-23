# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of cells whose list holds two axes, refused at the row: a row has
one, between its halves.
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
    ta = terminal("a", source = "r.%s.a" % name)
    tb = terminal("b", source = "r.%s.b" % name)
    body = terminal("body", source = "r.rail")
    if b == "vss":
        ports = [expose(port(a), ta), expose(port("vss"), sites = {"b": tb, "body": body})]
    else:
        ports = [expose(port(a), ta), expose(port(b), tb), expose(port("vss"), body)]
    return interface(ports = ports)

def layout():
    """The units' row, with two axes."""
    place_rows([cells("units", [subcell(unit, 0, "vdd", "bias"), "|", subcell(unit, 1, "bias", "vss"), "|"])])
