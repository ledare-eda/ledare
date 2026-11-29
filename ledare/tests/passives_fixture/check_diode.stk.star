# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Single diode D in a row, its diffusion terminal and tap rail exported."""

def layout():
    """Place D and export both its anode and cathode."""
    placed = place_rows([diodes("d", "D")])
    rail_net = placed.pins["d.rail"].net
    other_net = "c" if rail_net == "a" else "a"
    export(rail_net, terminal("d_rail", source = "d.rail"))
    export(other_net, contacts("d", other_net)[0])
