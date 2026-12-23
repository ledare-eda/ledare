# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A ring whose top rail stands below its bottom rail."""

def layout():
    ring_top = rail("ring_top", net("vss"))
    place_rows([
        rail("ring_bottom", net("vss"), ring = ring_top),
        row("tail", "M0", sd = "up"),
        ring_top,
    ])
