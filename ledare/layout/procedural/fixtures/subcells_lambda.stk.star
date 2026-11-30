# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of cells given a lambda, which names no subcell.
"""

def layout():
    """A row of cells of a pattern that is no subcell."""
    place_rows([cells("cells", lambda: None)])
