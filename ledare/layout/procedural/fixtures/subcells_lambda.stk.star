# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of a cell given a lambda, which names no subcell.
"""

def layout():
    """A row of a cell that is no subcell."""
    place_rows([cell("cells", lambda: None)])
