# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""A procedural parent of the resistor-load preamplifier that joins both pins of
each supply outside the cell.

vdd's two m3 pins reach the cell's top edge and vss's two m3 pins reach its
bottom edge: each runs on in m3 past its edge to a via up to m4, joined by an
m4 track beyond the box, exported as the supply's pin, while every other port's
pin is passed through.
"""

def _join_supply(preamp, signal, direction):
    """Run both m3 pins of `signal` past `preamp` in `direction` and join on m4."""
    pins = contacts(preamp, net(signal))
    vias = []
    for k, contact in enumerate(pins):
        v = via("%s_via_%d" % (signal, k), bottom = "m3", top = "m4", cuts = "two_y")
        segment("%s_run_%d" % (signal, k), contact, v, layer = "m3", direction = direction)
        vias.append(v)
    track = segment("%s_track" % signal, vias[0], vias[1], layer = "m4", direction = "right")
    if direction == "up":
        top_to_bottom(track, bound(preamp), name = "%s_above" % signal)
    else:
        top_to_bottom(bound(preamp), track, name = "%s_below" % signal)
    return track

def layout():
    """Place the preamplifier, join both pins of vdd and vss, and forward the rest.

    Returns:
        The authored physical interface for the supply-wrapped preamplifier.
    """
    preamp = cell("preamp", part("X"))
    place_rows([preamp])
    supply = _join_supply(preamp, "vdd", "up")
    ground = _join_supply(preamp, "vss", "down")
    return interface(
        landmarks = {
            "ground": midline(ground),
            "supply": midline(supply),
        },
        exports = [
            expose(port("vdd"), supply),
            expose(port("vss"), ground),
            forward(port("X.inp")),
            forward(port("X.inn")),
            forward(port("X.outp")),
            forward(port("X.outn")),
            forward(port("X.ibias")),
        ],
    )
