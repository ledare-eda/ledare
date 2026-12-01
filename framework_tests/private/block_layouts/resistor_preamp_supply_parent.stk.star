# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A procedural parent of the resistor-load preamplifier that joins both pins of
each supply outside the cell.

vdd's two m3 pins reach the cell's top edge and vss's two m3 pins reach its
bottom edge: each runs on in m3 past its edge to a via up to m4, joined by an
m4 track beyond the box, exported as the supply's pin, while every other port's
pin is passed through.
"""

def _join_supply(net, direction):
    """Run both m3 pins of `net` past `preamp` in `direction` and join on m4."""
    pins = contacts("preamp", net)
    vias = []
    for k, pin in enumerate(pins):
        v = via("%s_via_%d" % (net, k), bottom = "m3", top = "m4", cuts = "two_y")
        segment("%s_run_%d" % (net, k), pin, v, layer = "m3", direction = direction)
        vias.append(v)
    track = segment("%s_track" % net, vias[0], vias[1], layer = "m4", direction = "right")
    export(net, track)
    if direction == "up":
        above(track, bound("preamp"), name = "%s_above" % net)
    else:
        above(bound("preamp"), track, name = "%s_below" % net)

def layout():
    """Place the preamplifier, join both pins of vdd and vss, and pass the rest through."""
    place_rows([cells("preamp", "X")])
    _join_supply("vdd", "up")
    _join_supply("vss", "down")
    for net in ["inp", "inn", "outp", "outn", "ibias"]:
        for pin in contacts("preamp", net):
            export(net, pin)
