# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A ring of taps on two nets, which the rows' crate refuses at its bottom
rail."""

def layout():
    place_rows([
        rail("ring_top", "vdd"),
        row("tail", "M0", sd = "up"),
        rail("ring_bottom", "vss", ring = "ring_top"),
    ])
