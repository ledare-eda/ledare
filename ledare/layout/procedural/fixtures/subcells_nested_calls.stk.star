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
    ta = route_point("a", source = "r.%s.a" % name)
    tb = route_point("b", source = "r.%s.b" % name)
    body = route_point("body", source = "r.rail")
    if b == "vss":
        ports = [expose(net(a), ta), expose(net("vss"), sites = {"b": tb, "body": body})]
    else:
        ports = [expose(net(a), ta), expose(net(b), tb), expose(net("vss"), body)]
    return interface(exports = ports)

def slice(i):
    """A call of `unit` with R<i>'s index and nets, its pins passed through.

    Args:
      i: the resistor's index.
    """
    a, b = _NETS[i]
    units = cell("units", subcell(unit, i, a, b = b))
    place_rows([units])
    ports = []
    for signal in [a, b] + ([] if "vss" in (a, b) else ["vss"]):
        pins = contacts(units, net(signal))
        if len(pins) == 1:
            ports.append(expose(net(signal), pins[0]))
        else:
            ports.append(expose(net(signal), sites = {"p%d" % k: contact for k, contact in enumerate(pins)}))
    return interface(exports = ports)

def layout():
    """The block's rows, a row of cells for each resistor's slice."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        cell("first", subcell(slice, 0)),
        cell("second", subcell(slice, i = 1), mirrored = True),
        cell("third", subcell(slice, 2)),
        capacitors("cap", "C0", contacts = "left"),
    ])
