# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two rows' facing contacts on one via, as Stick's expansion lands two
facing gate straps on one: of each output, the loads' contact escaping
down to a via and the pair's escaping up to the same via, its lane shared
with it; and a column landed on the track of that via alone, up to the
top edge, the output's pin."""

def layout():
    """The rows, and each output's facing contacts on one via and its column."""
    loads = row("loads", "M3 M4", sd = "down")
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", "vdd"),
        loads,
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])
    ports = []
    for net in ["outn", "outp"]:
        [upper] = contacts(loads, net)
        [drain] = contacts(pair, net)
        down = access(net + "_load", upper, layer = "m2", side = "down")
        access(
            net + "_drain",
            drain,
            side = "up",
            landing = down.landing,
            envelope = [down.landing],
        )
        lift = via(net + "_lift", bottom = "m2", top = "m3", on = (down.landing, down.landing))
        top = boundary(net + "_top", layer = "m3", side = "top")
        ports.append(port(net, segment(net + "_column", lift, top, layer = "m3", direction = "up")))
    return interface(ports = ports)
