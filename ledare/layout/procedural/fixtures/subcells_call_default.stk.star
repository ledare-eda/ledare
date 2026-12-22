# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A call that gives a parameter its default's value, placed beside one
that leaves it to its default: the two bind the same values, so they are
one call, placed twice, refused at the second.
"""

def tail(device = "M0"):
    """`device` over its tap.

    Args:
      device: the transistor.
    """
    place_rows([row("tail", device, sd = "up"), rail("ground", net("vss"))])

def layout():
    """The tail's call, twice, written two ways."""
    place_rows([
        cell("tails", subcell(tail)),
        cell("more", subcell(tail, device = "M0")),
    ])
