# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A spacing of a net from two, three times the least, and the same metal
over the matched pair with none over either's gates: their records as the
graph holds them, each net and member in its order."""

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])

    spacing([net("outp")], [net("vss"), net("tail")], times = 3)
    same_metal([part("M1"), part("M2")], coverage = "none")
