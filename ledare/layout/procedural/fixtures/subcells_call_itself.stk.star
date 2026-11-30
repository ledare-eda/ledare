# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A function that places a call of itself with other arguments, refused in
the plan at its placing: a function places no call of itself, whatever its
arguments.
"""

def chain(i):
    """A link of the chain, which places the next.

    Args:
      i: the link's index.
    """
    place_rows([cells("next", subcell(chain, i + 1))])

def layout():
    """The chain's first link."""
    place_rows([cells("links", subcell(chain, 0))])
