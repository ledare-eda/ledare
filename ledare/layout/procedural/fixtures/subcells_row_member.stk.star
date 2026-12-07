# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell that draws M1, a member of the pair M1 and M2, whose M2 the
block's own layout draws, beside a call of another in one row of cells: the
pair split between two cuts is refused, and so is the member among other
cells, whose place against the block's axis its row keeps.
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

def half():
    """M1 alone, its pins its nets."""
    place_rows([row("half", "M1", sd = "up")])
    for net in ["outn", "tail"]:
        for pin in contacts("half", net):
            export(net, pin)
    for pin in gate("half", "inp"):
        export("inp", pin)

def layout():
    """The block's rows, the half's subcell beside a unit."""
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        cells("left", [half, subcell(unit, 0, "vdd", "bias")]),
        row("right", "M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
