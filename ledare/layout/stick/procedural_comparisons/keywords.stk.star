# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Mirrored rows, dummies, a rail's height and gaps of each word."""

def layout():
    loads = row("loads", "M3 | M4", sd = "down", dummies = 1)
    pair = row("pair", "M1 | M2", sd = "up")
    tail = row("tail", "M0", sd = "up")
    place_rows([rail("top", net("vdd"), width = 700), loads, pair, tail, rail("ground", net("vss"), contact_rows = 2)], gaps = [least_gap(loads, pair, 300), exact_gap(pair, tail, 200)])
