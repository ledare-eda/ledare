# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell called with a float that isn't finite, NaN, which equals
nothing, its own replay's value not either: refused at `subcell`.
"""

def tail(scale):
    """M0 over its tap.

    Args:
      scale: a float.
    """
    place_rows([row("tail", "M0", sd = "up"), rail("ground", net("vss"))])

def layout():
    """The tail's call."""
    place_rows([cell("tails", subcell(tail, float("nan")))])
