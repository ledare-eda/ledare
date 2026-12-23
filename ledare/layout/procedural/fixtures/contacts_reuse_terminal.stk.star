# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A terminal that the script makes of a contact's name, at the contact,
its native area "auto": `contacts` takes it for the contact's, as
`Design.bundle` takes one, and the graph holds it once, at its word."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])
    route_point("pair.outp.sd.3", source = "pair.outp.sd.3", native_area = "auto")
    [contact] = contacts(pair, net("outp"))
    return interface(exports = [expose(port("outp"), contact)])
