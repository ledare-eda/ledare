# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of cells given a function of parameters, which a subcell isn't.
"""

def taking(net):
    """A function of one parameter.

    Args:
      net: a net.
    """
    place_rows([rail("ground", net)])

def layout():
    """A row of cells of a pattern that is no subcell."""
    place_rows([cells("cells", taking)])
