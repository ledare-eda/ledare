# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A word of the host's called as a subcell, which is no function of the
script's own.
"""

def layout():
    """`row`'s call."""
    place_rows([cells("tails", subcell(row, "tail", "M0"))])
