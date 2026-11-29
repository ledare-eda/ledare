# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Mirrored rows, dummies, a rail's height and gaps of each word."""

def layout():
    place_rows([rail("top", "vdd", width = 700), row("loads", "M3 | M4", sd = "down", dummies = 1), row("pair", "M1 | M2", sd = "up"), row("tail", "M0", sd = "up"), rail("ground", "vss", contact_rows = 2)], gaps = [least_gap("loads", "pair", 300), exact_gap("pair", "tail", 200)])
