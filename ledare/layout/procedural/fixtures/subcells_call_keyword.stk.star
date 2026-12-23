# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A call whose `**kwargs` holds a keyword that is no name, refused at
`subcell`: a cut's name writes each keyword as it is.
"""

def tail(**more):
    """M0 over its tap.

    Args:
      **more: keywords.
    """
    place_rows([row("tail", "M0", sd = "up"), rail("ground", net("vss"))])

def layout():
    """The tail's call."""
    place_rows([cell("tails", subcell(tail, **{"a.b": 0}))])
