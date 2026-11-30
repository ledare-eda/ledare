# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A terminal of a contact's name whose native area is off, which
`contacts` refuses for the contact's."""

def layout():
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])
    terminal("pair.outp.sd.3", source = "pair.outp.sd.3")
    contacts("pair", "outp")
