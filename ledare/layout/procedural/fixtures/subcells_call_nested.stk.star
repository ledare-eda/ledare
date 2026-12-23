# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A call given a list that holds a tuple, refused at `subcell`: a list's
or a tuple's items are plain values that hold no list or tuple.
"""

def tail(items):
    """M0 over its tap.

    Args:
      items: a list.
    """
    place_rows([row("tail", "M0", sd = "up"), rail("ground", net("vss"))])

def layout():
    """The tail's call."""
    place_rows([cell("tails", subcell(tail, [(1,), [2]]))])
