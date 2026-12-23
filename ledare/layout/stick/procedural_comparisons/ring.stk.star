# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A guard ring of the ground's taps around the pair and the tail."""

def layout():
    outer = rail("outer", net("vss"))
    place_rows([rail("top", net("vdd")), row("loads", "M3 M4", sd = "down"), outer, row("pair", "M1 M2", sd = "up"), row("tail", "M0", sd = "up"), rail("ground", net("vss"), ring = outer)])
