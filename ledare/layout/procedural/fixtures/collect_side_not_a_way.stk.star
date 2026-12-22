# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A collector with a side for each contact, one of which is no way that an
escape leaves its contact."""

def layout():
    loads = row("loads", "M3 M4", sd = "down")
    place_rows([
        rail("top", net("vdd")),
        loads,
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    collect("route", contacts(loads, net("vdd")), layer = "m2", side = ["up", "down", "left"])
