# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A collector with a side for each of its contacts, the loads' vdd
sources: each access leaves its contact on its own side, in the
contacts' order."""

def layout():
    place_rows([
        rail("top", "vdd"),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", "vss"),
    ])

    collect("route", contacts("loads", "vdd"), layer = "m2", side = ["down", "up", "down"])
