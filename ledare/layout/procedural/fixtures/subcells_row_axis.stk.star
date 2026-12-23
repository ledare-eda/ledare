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
    ta = route_point("a", source = "r.%s.a" % name)
    tb = route_point("b", source = "r.%s.b" % name)
    body = route_point("body", source = "r.rail")
    if b == "vss":
        ports = [expose(net(a), ta), expose(net("vss"), sites = {"b": tb, "body": body})]
    else:
        ports = [expose(net(a), ta), expose(net(b), tb), expose(net("vss"), body)]
    return interface(exports = ports)

def core():
    """The pair, M1 | M2, about its axis, its pins its nets."""
    pair = row("pair", "M1 | M2", sd = "up")
    place_rows([pair])
    ports = []
    for signal in ["inp", "inn", "outp", "outn", "tail"]:
        pins = contacts(pair, net(signal)) if signal in ("outp", "outn", "tail") else gate(pair, net(signal))
        if len(pins) == 1:
            ports.append(expose(net(signal), pins[0]))
        else:
            ports.append(expose(net(signal), sites = {"p%d" % k: contact for k, contact in enumerate(pins)}))
    return interface(exports = ports)

def layout():
    """The block's rows, the pair's subcell beside a unit."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        cells("middle", [subcell(core), subcell(unit, 0, "vdd", "bias")]),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
