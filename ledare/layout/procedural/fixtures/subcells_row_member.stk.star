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
    ta = terminal("a", source = "r.%s.a" % name)
    tb = terminal("b", source = "r.%s.b" % name)
    body = terminal("body", source = "r.rail")
    if b == "vss":
        ports = [port(a, ta), port("vss", sites = {"b": tb, "body": body})]
    else:
        ports = [port(a, ta), port(b, tb), port("vss", body)]
    return interface(ports = ports)

def half():
    """M1 alone, its pins its nets."""
    half_row = row("half", "M1", sd = "up")
    place_rows([half_row])
    ports = []
    for net in ["outn", "tail"]:
        pins = contacts(half_row, net)
        if len(pins) == 1:
            ports.append(port(net, pins[0]))
        else:
            ports.append(port(net, sites = {"p%d" % k: pin for k, pin in enumerate(pins)}))
    inp_pins = gate(half_row, "inp")
    ports.append(port("inp", sites = {"p%d" % k: pin for k, pin in enumerate(inp_pins)}) if len(inp_pins) > 1 else port("inp", inp_pins[0]))
    return interface(ports = ports)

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
