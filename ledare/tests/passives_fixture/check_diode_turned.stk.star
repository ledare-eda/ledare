# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Single diode D drawn in a subcell and turned 90 degrees."""

def one():
    """Diode D upright, its diffusion terminal and tap rail exported.

    Returns:
      The authored physical interface.
    """
    placed = place_rows([diodes("d", "D")])
    rail_net = placed.pins["d.rail"].net
    other_net = "c" if rail_net == "a" else "a"
    return interface(
        ports = [
            port(rail_net, terminal("d_rail", source = "d.rail")),
            port(other_net, contacts("d", other_net)[0]),
        ],
    )

def layout():
    """Place the diode subcell turned 90 degrees and pass through both pins."""
    place_rows([cells("core", one, turned = {"one": 90})])
    return interface(
        ports = [
            port("a", contacts("core", "a")[0]),
            port("c", contacts("core", "c")[0]),
        ],
    )
