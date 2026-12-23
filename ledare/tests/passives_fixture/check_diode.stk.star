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
    rail_net = placed.contacts["d.rail"].net
    other_net = net("c") if rail_net == net("a") else net("a")
    return interface(
        exports = [
            expose(port(rail_net), route_point("d_rail", source = "d.rail")),
            expose(port(other_net), contacts(d, other_net)[0]),
        ],
    )
