# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Each row's word with each keyword that it takes: the loads mirrored,
their sources and drains facing down, a dummy finger at each end; the pair
mirrored, not butted; the top rail 700 nm high and the ground's two contact
rows; the bias divider's resistors, R0 turned over; and a gap of each word,
and one of none."""

def layout():
    loads = row("loads", "M3 | M4", sd = "down", dummies = 1)
    pair = row("pair", "M1 | M2", sd = "up", butted = False)
    tail = row("tail", "M0", sd = "up")
    ground = rail("ground", net("vss"), contact_rows = 2)
    place_rows(
        [
            rail("top", net("vdd"), width = 700),
            loads,
            pair,
            tail,
            ground,
            resistors("divider", "R0 R1", tap = "down", turned = [part("R0")]),
        ],
        gaps = [
            least_gap(loads, pair, 300),
            exact_gap(tail, pair, 200),
            least_gap(tail, ground, None),
        ],
    )
