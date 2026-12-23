# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A landing on a collector of three contacts, the loads' vdd sources: on
its track between the first contact's via and the last's."""

def layout():
    loads = row("loads", "M3 M4", sd = "down")
    place_rows([
        rail("top", net("vdd")),
        loads,
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    supply = collect("supply", contacts(loads, net("vdd")), layer = "m2", side = "up")
    land("supply_column", supply, top = "m3")
