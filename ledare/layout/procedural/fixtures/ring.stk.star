# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A guard ring of the ground's taps around the pair and the tail, its top
rail named by its bottom rail's `ring`."""

def layout():
    ring_top = rail("ring_top", net("vss"))
    place_rows([
        ring_top,
        row("pair", "M1 | M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ring_bottom", net("vss"), ring = ring_top),
    ])
