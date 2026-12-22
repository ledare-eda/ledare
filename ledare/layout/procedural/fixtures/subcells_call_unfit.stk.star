# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A call of a subcell whose arguments don't fit its function's
parameters, refused at `subcell`.
"""

def tail(device, sd = "up"):
    """`device` over its tap.

    Args:
      device: the transistor.
      sd: where its contacts reach.
    """
    place_rows([row("tail", device, sd = sd), rail("ground", net("vss"))])

def layout():
    """The tail's call with an argument too many."""
    place_rows([cell("tails", subcell(tail, "M0", "up", "down"))])
