# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A ring whose top rail stands below its bottom rail."""

def layout():
    place_rows([
        rail("ring_bottom", "vss", ring = "ring_top"),
        row("tail", "M0", sd = "up"),
        rail("ring_top", "vss"),
    ])
