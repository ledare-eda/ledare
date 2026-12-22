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
        ports = [expose(port(a), ta), expose(port("vss"), sites = {"b": tb, "body": body})]
    else:
        ports = [expose(port(a), ta), expose(port(b), tb), expose(port("vss"), body)]
    return interface(ports = ports)

def half():
    """M1 alone, its pins its nets."""
    half_row = row("half", "M1", sd = "up")
    place_rows([half_row])
    ports = []
    for signal in ["outn", "tail"]:
        pins = contacts(half_row, net(signal))
        if len(pins) == 1:
            ports.append(expose(port(signal), pins[0]))
        else:
            ports.append(expose(port(signal), sites = {"p%d" % k: contact for k, contact in enumerate(pins)}))
    inp_pins = gate(half_row, net("inp"))
    ports.append(expose(port("inp"), sites = {"p%d" % k: contact for k, contact in enumerate(inp_pins)}) if len(inp_pins) > 1 else expose(port("inp"), inp_pins[0]))
    return interface(ports = ports)

def layout():
    """The block's rows, the half's subcell beside a unit."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        cells("left", [subcell(half), subcell(unit, 0, "vdd", "bias")]),
        row("right", "M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
