# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell whose arguments are references, which its part records by their
kinds and its own run looks up again: the transistor that it draws, its nets,
one by name, and the nets of its supplies, a default that the call gives too,
so that the call is the one that leaves it out.
"""

def tail(device, nets, ground, supplies = (net("vdd"), net("vss"))):
    """`device` over its tap, its gate, its drain and its rail its pins.

    Args:
      device: the transistor.
      nets: its gate's net and its drain's.
      ground: its source's net, a supply.
      supplies: the block's supplies.
    """
    if ground not in supplies or nets[0] in supplies or ground == nets[1]:
        fail("%s is no supply of %s" % (ground, supplies))
    if device != part("M0") or device == pin("M0.d"):
        fail("%s isn't the tail" % device)
    tail_row = row("tail", device.name, sd = "up")
    place_rows([tail_row, rail("ground", ground)])
    pins = {contact.net: contact for contact in gate(tail_row, nets[0]) + contacts(tail_row, nets[1])}
    return interface(
        ports = [expose(port(signal), pins[signal]) for signal in nets] + [
            expose(port(ground), terminal("ground_pin", source = "ground.rail")),
        ],
    )

def layout():
    """The block's rows, the tail's drawn apart."""
    tails = subcell(
        tail,
        part("M0"),
        [net("bias"), net("tail")],
        ground = net("vss"),
        supplies = (net("vdd"), net("vss")),
    )
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        cell("tails", tails),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
