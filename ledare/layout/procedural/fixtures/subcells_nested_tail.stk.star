# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The tail drawn apart two levels deep: the block's own layout places
`lower`, which places `tail` alone and passes its pins through, each its
own pin of its net, so that `lower`'s ports are `tail`'s.
"""

def lower():
    """The tail's subcell in a row of cells, its pins passed through."""
    tails = cell("tails", subcell(tail))
    place_rows([tails])
    ports = []
    for signal in ["bias", "tail", "vss"]:
        pins = contacts(tails, net(signal))
        if len(pins) == 1:
            ports.append(expose(net(signal), pins[0]))
        else:
            ports.append(expose(net(signal), sites = {"p%d" % k: contact for k, contact in enumerate(pins)}))
    return interface(exports = ports)

def tail():
    """M0 over its tap, its gate, its drain and its rail its pins."""
    tail_row = row("tail", "M0", sd = "up")
    place_rows([tail_row, rail("ground", net("vss"))])
    bias_pins = gate(tail_row, net("bias"))
    tail_pins = contacts(tail_row, net("tail"))
    return interface(
        exports = [
            expose(net("bias"), sites = {"p%d" % k: contact for k, contact in enumerate(bias_pins)}) if len(bias_pins) > 1 else expose(net("bias"), bias_pins[0]),
            expose(net("tail"), sites = {"p%d" % k: contact for k, contact in enumerate(tail_pins)}) if len(tail_pins) > 1 else expose(net("tail"), tail_pins[0]),
            expose(net("vss"), route_point("ground_pin", source = "ground.rail")),
        ],
    )

def layout():
    """The block's rows, the tail's row of cells among them."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        cell("lowers", subcell(lower)),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
