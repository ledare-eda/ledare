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
        rail("top", net("vdd")),
        loads,
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])
    ports = []
    for signal in ["outn", "outp"]:
        [upper] = contacts(loads, net(signal))
        [drain] = contacts(pair, net(signal))
        down = access(signal + "_load", upper, layer = "m2", side = "down")
        access(
            signal + "_drain",
            drain,
            side = "up",
            landing = down.landing,
            envelope = [down.landing],
        )
        lift = via(signal + "_lift", bottom = "m2", top = "m3", on = (down.landing, down.landing))
        top = boundary(signal + "_top", layer = "m3", side = "top")
        ports.append(expose(port(signal), segment(signal + "_column", lift, top, layer = "m3", direction = "up")))
    return interface(exports = ports)
