# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell with an axis of its own, the pair's, beside a call of another
in one row of cells: refused at the row, as the row's centring among other
cells would move its axis off the row's.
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
        ports = [port(a, ta), port("vss", sites = {"b": tb, "body": body})]
    else:
        ports = [port(a, ta), port(b, tb), port("vss", body)]
    return interface(ports = ports)

def core():
    """The pair, M1 | M2, about its axis, its pins its nets."""
    pair = row("pair", "M1 | M2", sd = "up")
    place_rows([pair])
    ports = []
    for net in ["inp", "inn", "outp", "outn", "tail"]:
        pins = contacts(pair, net) if net in ("outp", "outn", "tail") else gate(pair, net)
        if len(pins) == 1:
            ports.append(port(net, pins[0]))
        else:
            ports.append(port(net, sites = {"p%d" % k: pin for k, pin in enumerate(pins)}))
    return interface(ports = ports)

def layout():
    """The block's rows, the pair's subcell beside a unit."""
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        cells("middle", [core, subcell(unit, 0, "vdd", "bias")]),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
