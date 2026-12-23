# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A terminal of a contact's name whose native area is off, which
`contacts` refuses for the contact's."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        pair,
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])
    route_point("pair.outp.sd.3", source = "pair.outp.sd.3")
    contacts(pair, net("outp"))
