# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rows' words given what `p()` and `value_in` read: the loads' sources
and drains and their dummies, a rail's height that no field states, None,
and the gap between the pair and the tail."""

dummies = int(value_in(p().current, "uA")) // 10

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    tail = row("tail", "M0", sd = "up")
    place_rows(
        [
            rail("top", net("vdd")),
            row("loads", "M3 M4", sd = p().sd, dummies = dummies),
            pair,
            tail,
            rail("ground", net("vss"), width = p().wire_width),
        ],
        gaps = [least_gap(pair, tail, p().gap)],
    )
