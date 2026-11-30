# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A guard ring of the ground's taps around the pair and the tail, its top
rail named by its bottom rail's `ring`."""

def layout():
    place_rows([
        rail("ring_top", "vss"),
        row("pair", "M1 | M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ring_bottom", "vss", ring = "ring_top"),
    ])
