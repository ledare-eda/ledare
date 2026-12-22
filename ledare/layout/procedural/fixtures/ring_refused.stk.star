# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A ring of taps on two nets, which the rows' crate refuses at its bottom
rail."""

def layout():
    ring_top = rail("ring_top", net("vdd"))
    place_rows([
        ring_top,
        row("tail", "M0", sd = "up"),
        rail("ring_bottom", net("vss"), ring = ring_top),
    ])
