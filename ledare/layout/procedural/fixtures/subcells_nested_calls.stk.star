# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Each resistor of the bias divider drawn apart by a call of one function,
`slice(i)`, which the block's own layout places three times, the second
mirrored, each placing a call of `unit` with its resistor's index and nets,
two levels deep: each call is a cut of its own, named after its function
and its arguments, whose part records them, and two calls that bind alike,
as `subcell(slice, 1)` and `subcell(slice, i = 1)`, are one.
"""

# The nets of each resistor's terminals, `a` and `b`.
_NETS = {0: ("vdd", "bias"), 1: ("bias", "vss"), 2: ("bias", "vss")}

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

def slice(i):
    """A call of `unit` with R<i>'s index and nets, its pins passed through.

    Args:
      i: the resistor's index.
    """
    a, b = _NETS[i]
    place_rows([cells("units", subcell(unit, i, a, b = b))])
    for net in [a, b] + ([] if "vss" in (a, b) else ["vss"]):
        for pin in contacts("units", net):
            export(net, pin)

def layout():
    """The block's rows, a row of cells for each resistor's slice."""
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        cells("first", subcell(slice, 0)),
        cells("second", subcell(slice, i = 1), mirrored = [subcell(slice, 1).name]),
        cells("third", subcell(slice, 2)),
        capacitors("cap", "C0", contacts = "left"),
    ])
