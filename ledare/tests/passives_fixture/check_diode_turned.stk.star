# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Single diode D drawn in a subcell and turned 90 degrees."""

def one():
    """Diode D upright, its diffusion terminal and tap rail exported."""
    placed = place_rows([diodes("d", "D")])
    rail_net = placed.pins["d.rail"].net
    other_net = "c" if rail_net == "a" else "a"
    export(rail_net, terminal("d_rail", source = "d.rail"))
    export(other_net, contacts("d", other_net)[0])

def layout():
    """Place the diode subcell turned 90 degrees and pass through both pins."""
    place_rows([cells("core", one, turned = {"one": 90})])
    for net in ("a", "c"):
        for pin in contacts("core", net):
            export(net, pin)
