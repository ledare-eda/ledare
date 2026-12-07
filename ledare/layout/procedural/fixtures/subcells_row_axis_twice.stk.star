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
    export(a, terminal("a", source = "r.%s.a" % name))
    export(b, terminal("b", source = "r.%s.b" % name))
    export("vss", terminal("body", source = "r.rail"))

def layout():
    """The units' row, with two axes."""
    place_rows([cells("units", [subcell(unit, 0, "vdd", "bias"), "|", subcell(unit, 1, "bias", "vss"), "|"])])
