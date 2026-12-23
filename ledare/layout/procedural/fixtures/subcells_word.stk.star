# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of cells given a word of the host's, `row`, which is no function of
the script's own.
"""

def layout():
    """A row of a cell that is no subcell."""
    place_rows([cell("cells", row)])
