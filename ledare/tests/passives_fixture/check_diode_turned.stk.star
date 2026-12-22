# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Single diode D drawn in a subcell and turned 90 degrees."""

def one():
    """Diode D upright, its diffusion terminal and tap rail exported.

    Returns:
      The authored physical interface.
    """
    d = diodes("d", "D")
    placed = place_rows([d])
    rail_net = placed.pins["d.rail"].net
    other_net = net("c") if rail_net == net("a") else net("a")
    return interface(
        ports = [
            expose(port(rail_net), terminal("d_rail", source = "d.rail")),
            expose(port(other_net), contacts(d, other_net)[0]),
        ],
    )

def layout():
    """Place the diode subcell turned 90 degrees and pass through both pins."""
    core = cell("core", subcell(one), turned = 90)
    place_rows([core])
    return interface(
        ports = [
            expose(port("a"), contacts(core, net("a"))[0]),
            expose(port("c"), contacts(core, net("c"))[0]),
        ],
    )
