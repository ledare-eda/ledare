# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of cells given a word of the host's, `row`, which is no function of
the script's own.
"""

def layout():
    """A row of cells of a pattern that is no subcell."""
    place_rows([cells("cells", row)])
