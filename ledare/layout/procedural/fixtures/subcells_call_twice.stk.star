# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A call of a function placed twice, written two ways that bind alike,
refused at the second, naming the first's line: a call is one cut.
"""

def tail(device):
    """`device` over its tap.

    Args:
      device: the transistor.
    """
    place_rows([row("tail", device, sd = "up"), rail("ground", net("vss"))])

def layout():
    """The tail's call placed by two rows of cells."""
    place_rows([
        cell("tails", subcell(tail, "M0")),
        cell("more", subcell(tail, device = "M0")),
    ])
