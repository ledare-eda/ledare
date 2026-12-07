# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two calls of one function on either side of a row's axis: refused at the
row, as a mirrored row's halves are each other's images, each two cells at
mirrored places one cell, and each call is a cell of its own.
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
    """The units' mirrored row."""
    first = subcell(unit, 0, "vdd", "bias")
    place_rows([cells("units", [first, "|", subcell(unit, 1, "bias", "vss")], mirrored = [first.name])])
