# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of a cell whose call leaves out an argument that its function takes.
"""

def taking(signal):
    """A function of one parameter.

    Args:
      signal: a net's name.
    """
    place_rows([rail("ground", net(signal))])

def layout():
    """A row of the call without its argument."""
    place_rows([cell("cells", subcell(taking))])
