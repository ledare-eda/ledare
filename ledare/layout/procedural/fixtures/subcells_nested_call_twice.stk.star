# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A call placed by two layouts, the block's own and a subcell's, refused
in the plan at the second placing, naming the first's line.
"""

def tail(device):
    """`device` over its tap.

    Args:
      device: the transistor.
    """
    place_rows([row("tail", device, sd = "up"), rail("ground", net("vss"))])

def outer():
    """The tail's call, placed again."""
    place_rows([cell("tails", subcell(tail, "M0"))])

def layout():
    """The tail's call and `outer`, which places it too."""
    place_rows([
        cell("tails", subcell(tail, "M0")),
        cell("outers", subcell(outer)),
    ])
