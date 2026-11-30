# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A lambda called as a subcell, which no `def` of the script's top level
defines.
"""

def layout():
    """A lambda's call."""
    place_rows([cells("tails", subcell(lambda i: None, 1))])
