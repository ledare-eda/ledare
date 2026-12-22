# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The tail drawn apart two levels deep: the block's own layout places
`lower`, which places `tail` alone and passes its pins through, each its
own pin of its net, so that `lower`'s ports are `tail`'s.
"""

def lower():
    """The tail's subcell in a row of cells, its pins passed through."""
    tails = cells("tails", tail)
    place_rows([tails])
    ports = []
    for net in ["bias", "tail", "vss"]:
        pins = contacts(tails, net)
        if len(pins) == 1:
            ports.append(port(net, pins[0]))
        else:
            ports.append(port(net, sites = {"p%d" % k: pin for k, pin in enumerate(pins)}))
    return interface(ports = ports)

def tail():
    """M0 over its tap, its gate, its drain and its rail its pins."""
    tail_row = row("tail", "M0", sd = "up")
    place_rows([tail_row, rail("ground", "vss")])
    bias_pins = gate(tail_row, "bias")
    tail_pins = contacts(tail_row, "tail")
    return interface(
        ports = [
            port("bias", sites = {"p%d" % k: pin for k, pin in enumerate(bias_pins)}) if len(bias_pins) > 1 else port("bias", bias_pins[0]),
            port("tail", sites = {"p%d" % k: pin for k, pin in enumerate(tail_pins)}) if len(tail_pins) > 1 else port("tail", tail_pins[0]),
            port("vss", terminal("ground_pin", source = "ground.rail")),
        ],
    )

def layout():
    """The block's rows, the tail's row of cells among them."""
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        cells("lowers", lower),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
