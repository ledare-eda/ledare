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
    export(a, terminal("a", source = "r.%s.a" % name))
    export(b, terminal("b", source = "r.%s.b" % name))
    export("vss", terminal("body", source = "r.rail"))

def layout():
    """The units' row, R0's call twice."""
    place_rows([cells("units", [subcell(unit, 0, "vdd", "bias"), subcell(unit, i = 0, a = "vdd", b = "bias")])])
