# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Single diode D in a row, its diffusion terminal and tap rail exported."""

def layout():
    """Place D and export both its anode and cathode.

    Returns:
      The authored physical interface.
    """
    d = diodes("d", "D")
    placed = place_rows([d])
    rail_net = placed.pins["d.rail"].net
    other_net = "c" if rail_net == "a" else "a"
    return interface(
        ports = [
            port(rail_net, terminal("d_rail", source = "d.rail")),
            port(other_net, contacts(d, other_net)[0]),
        ],
    )
